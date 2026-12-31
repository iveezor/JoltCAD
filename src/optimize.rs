//! Loop and Catmull-Clark subdivision and UV-aware endpoint quadric simplification.
//! Topological vertices are welded by position. Corner attributes stay split.
use crate::{Mesh, scene::MAX_TRIS as LIMIT};
use glam::{DVec3, Vec2, Vec3};
use std::{borrow::Cow, collections::HashMap};

pub const HELP: &str = "subdivide id [levels=1 [crease=180]]
catmull id [levels=1 [crease=180]]
decimate S target|50% [polish=1]
character id [target=20000 [polish=1]]";

type Res<T> = Result<T, String>;
const NONE: u32 = u32::MAX;

pub fn is_edit(op: &str) -> bool {
    matches!(op, "subdivide" | "catmull" | "decimate" | "character")
}

pub fn edit(mesh: &Mesh, op: &str, args: &[&str]) -> Res<Mesh> {
    edit_in_budget(mesh, op, args, LIMIT).map(Cow::into_owned)
}

/// A scene can keep its shared mesh when reduction has nothing to do.
pub(crate) fn edit_in_budget<'a>(
    mesh: &'a Mesh,
    op: &str,
    args: &[&str],
    available: usize,
) -> Res<Cow<'a, Mesh>> {
    match op {
        "subdivide" | "catmull" if args.len() <= 2 => {
            let levels = args
                .first()
                .unwrap_or(&"1")
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=6).contains(n))
                .ok_or("levels must be 1..6")?;
            let crease = args
                .get(1)
                .unwrap_or(&"180")
                .parse::<f32>()
                .ok()
                .filter(|v| (0.0..=180.).contains(v))
                .ok_or("crease angle must be 0..180 degrees")?;
            if mesh.indices.len() > 3 * available / (1 << (2 * levels)) {
                return Err(
                    "subdivision exceeds 2M scene triangles, reduce levels or remove objects"
                        .into(),
                );
            }
            let cat = op == "catmull";
            let mut output = subdivide(
                mesh,
                crease,
                cat.then_some(false),
                available / (1 << (2 * (levels - 1))),
            )?;
            for _ in 1..levels {
                output = subdivide(&output, crease, cat.then_some(true), available)?
            }
            Topology::read(&output)?;
            Ok(Cow::Owned(output))
        }
        "decimate" | "thin" | "character"
            if args.len() <= 2 && (op == "character" || !args.is_empty()) =>
        {
            let target = args
                .first()
                .unwrap_or(&"20000")
                .parse::<usize>()
                .ok()
                .filter(|n| (4..=LIMIT).contains(n))
                .ok_or("triangle budget must be 4..2000000")?;
            let polish = match *args.get(1).unwrap_or(&"1") {
                "0" => false,
                "1" => true,
                _ => return Err("polish flag must be 0 or 1".into()),
            };
            if op == "thin" {
                return thinned(mesh, target, polish).map(Cow::Owned);
            }
            simplify(mesh, target, polish)
        }
        _ => Err(format!(
            "expected {}",
            HELP.lines()
                .find(|line| line.starts_with(op))
                .unwrap_or(HELP)
        )),
    }
}

#[inline]
fn next(h: usize) -> usize {
    if h % 3 == 2 { h - 2 } else { h + 1 }
}
#[inline]
fn prev(h: usize) -> usize {
    if h.is_multiple_of(3) { h + 2 } else { h - 1 }
}
fn key<const N: usize>(p: [f32; N]) -> [u32; N] {
    p.map(crate::parse::f32_key)
}
fn pos(m: &Mesh, i: u32) -> Vec3 {
    m.positions[i as usize].into()
}
fn normal(m: &Mesh, i: u32) -> Vec3 {
    m.normals[i as usize].into()
}
fn uv(m: &Mesh, i: u32) -> Vec2 {
    m.uvs[i as usize].into()
}

struct Topology {
    points: Vec<Vec3>,
    // Render vertex index -> topological point.
    weld: Vec<u32>,
    // Oriented halfedge starting at each corner -> reversed halfedge.
    twin: Vec<u32>,
}

impl Topology {
    fn read(m: &Mesh) -> Res<Self> {
        if m.indices.is_empty()
            || !m.indices.len().is_multiple_of(3)
            || m.indices.len() > LIMIT * 3
            || m.positions.len() != m.uvs.len()
            || m.positions.len() != m.normals.len()
            || m.indices.iter().any(|&i| i as usize >= m.positions.len())
        {
            return Err("invalid mesh dimensions or indices".into());
        }
        let mut points = Vec::new();
        let mut weld = Vec::with_capacity(m.positions.len());
        let mut names = HashMap::new();
        for (i, &p) in m.positions.iter().enumerate() {
            if !Vec3::from(p).is_finite()
                || !Vec2::from(m.uvs[i]).is_finite()
                || Vec3::from(m.normals[i]).try_normalize().is_none()
            {
                return Err("nonfinite attributes or zero normal".into());
            }
            let id = *names.entry(key(p)).or_insert_with(|| {
                points.push(p.into());
                (points.len() - 1) as u32
            });
            weld.push(id);
        }
        drop(names);
        let mut twin = vec![NONE; m.indices.len()];
        let mut edges = HashMap::with_capacity(m.indices.len() / 2);
        let point = |c: usize| weld[m.indices[c] as usize];
        for (f, &tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = tri.map(|i| pos(m, i));
            let [u, v, w] = tri.map(|i| uv(m, i));
            let det = (v - u).perp_dot(w - u);
            if (b - a).cross(c - a).try_normalize().is_none() || !det.is_finite() || det == 0. {
                return Err(format!("triangle {f} has degenerate geometry or UVs"));
            }
            for i in 3 * f..3 * f + 3 {
                let (a, b) = (point(i), point(next(i)));
                let j = *edges.entry((a.min(b), a.max(b))).or_insert(i);
                if i != j {
                    if twin[j] != NONE || point(j) == a {
                        return Err("nonmanifold or inconsistently oriented edge".into());
                    }
                    twin[i] = j as u32;
                    twin[j] = i as u32;
                }
            }
        }
        drop(edges);
        if twin.contains(&NONE) {
            return Err(OPEN.into());
        }
        // Check one connected cycle per welded vertex, including at UV seams.
        let mut visited = vec![false; twin.len()];
        let mut touched = vec![false; points.len()];
        for i in 0..twin.len() {
            if visited[i] {
                continue;
            }
            let p = point(i) as usize;
            if touched[p] {
                return Err("nonmanifold vertex at coincident positions".into());
            }
            touched[p] = true;
            let mut j = i;
            let mut count = 0;
            loop {
                visited[j] = true;
                count += 1;
                j = next(twin[j] as usize);
                if j == i {
                    break;
                }
            }
            if count < 3 {
                return Err("duplicate or folded pair of triangles".into());
            }
        }
        Ok(Self { points, weld, twin })
    }
}

#[derive(Default)]
struct Stencil {
    sum: Vec3,
    count: usize,
    sharp_sum: Vec3,
    sharp_count: usize,
}

impl Stencil {
    fn smooth(&self, p: Vec3) -> Vec3 {
        match self.sharp_count {
            2 => p * 0.75 + self.sharp_sum * 0.125,
            3.. => p,
            _ if self.count > 0 => {
                let n = self.count as f32;
                let b = (0.625 - (0.375 + 0.25 * (std::f32::consts::TAU / n).cos()).powi(2)) / n;
                p * (1. - b * n) + self.sum * b
            }
            _ => p,
        }
    }
}

fn weighted(n: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    n * a.cross(b).length().atan2(a.dot(b))
}

// Very long, thin triangles (e.g. a triangulated cap) can fold under an
// unrestricted smoothing step. Back off only the offending stencil weights towards
// the exact midpoint split. Smooth and hard fans share one geometric weight.
fn protect_orientation(
    m: &Mesh,
    t: &Topology,
    even: &[u32],
    odd: &[u32],
    cage: Option<&Cage>,
    geom: &[Vec3],
    points: &mut [Vec3],
) -> Res<()> {
    let mut problematic = Vec::new();
    let scan = |points: &[Vec3], problematic: &mut Vec<u32>| {
        problematic.clear();
        if let Some(g) = cage {
            for i in 0..m.indices.len() {
                if g.diagonal[i] {
                    continue;
                }
                let j = g.before(i, t);
                let a = even[i];
                let b = odd[i];
                let c = g.center[i / 3];
                let d = odd[j];
                for face in [[a, b, c], [a, c, d]] {
                    let [u, v, w] = face.map(|id| points[id as usize]);
                    if (v - u).cross(w - u).dot(geom[i / 3]) <= 0. {
                        // Face centers are always at their linear positions.
                        problematic.push(a);
                        problematic.push(if face[1] == c { d } else { b });
                    }
                }
            }
            return;
        }

        for i in (0..m.indices.len()).step_by(3) {
            let [a, b, c] = [even[i], even[i + 1], even[i + 2]];
            let [x, y, z] = [odd[i], odd[i + 1], odd[i + 2]];
            let [p, q, r] = [i, i + 1, i + 2].map(|k| pos(m, m.indices[k]));
            let reference = (q - p).cross(r - p);
            let minimum = reference.length_squared() * 0.0025;
            for face in [[a, x, z], [b, y, x], [c, z, y], [x, y, z]] {
                let [u, v, w] = face.map(|id| points[id as usize]);
                if (v - u).cross(w - u).dot(reference) <= minimum {
                    problematic.extend(face);
                }
            }
        }
    };
    scan(points, &mut problematic);
    if problematic.is_empty() {
        return Ok(());
    }
    let initial = points.to_vec();
    let mut base = points.to_vec();
    let mut alias = vec![0; points.len()];
    for i in 0..m.indices.len() {
        let p = even[i] as usize;
        base[p] = pos(m, m.indices[i]);
        alias[p] = t.weld[m.indices[i] as usize] as usize;
        if odd[i] != NONE {
            let q = odd[i] as usize;
            base[q] = (base[p] + pos(m, m.indices[next(i)])) * 0.5;
            alias[q] = t.points.len() + i.min(t.twin[i] as usize);
        }
    }
    let mut strength = vec![1f32; t.points.len() + m.indices.len()];
    let mut changed = vec![0u8; strength.len()];
    for pass in 1..=16 {
        for &v in &problematic {
            let slot = alias[v as usize];
            if changed[slot] != pass {
                strength[slot] *= 0.5;
                changed[slot] = pass;
            }
        }
        for (i, p) in points.iter_mut().enumerate() {
            let s = strength[alias[i]];
            if s < 1. {
                *p = base[i].lerp(initial[i], s)
            }
        }
        scan(points, &mut problematic);
        if problematic.is_empty() {
            return Ok(());
        }
    }
    Err("subdivision could not preserve winding, use a smaller crease angle".into())
}

// Recover unambiguous planar quads without merging across texture or
// shading seams. Subsequent levels have explicit, ordered child pairs.
struct Cage {
    diagonal: Vec<bool>,
    center: Vec<u32>,
    texture: Vec<Vec2>,
}
impl Cage {
    fn before(&self, i: usize, t: &Topology) -> usize {
        let j = prev(i);
        if self.diagonal[j] {
            prev(t.twin[j] as usize)
        } else {
            j
        }
    }
}
fn cage(
    m: &Mesh,
    t: &Topology,
    geom: &mut [Vec3],
    points: &mut Vec<Vec3>,
    paired: bool,
    limit: usize,
) -> Res<Cage> {
    let mut diagonal = vec![false; m.indices.len()];
    let mut center = vec![NONE; geom.len()];
    let mut texture = vec![Vec2::ZERO; geom.len()];
    let p = |i: usize| pos(m, m.indices[i]);
    let st = |i: usize| uv(m, m.indices[i]);
    let diagonal_valid = |i: usize, j: usize, normal: Vec3| {
        if !same(m, m.indices[i], m.indices[next(j)]) || !same(m, m.indices[j], m.indices[next(i)])
        {
            return false;
        }
        let coords = [i, prev(j), j, prev(i)];
        let d = p(i).distance_squared(p(j));
        let mut sign = 0.;
        for k in 0..4 {
            let a = coords[k];
            let b = coords[(k + 1) % 4];
            let c = coords[(k + 2) % 4];
            if p(a).distance_squared(p(b)) > d || (p(b) - p(a)).cross(p(c) - p(a)).dot(normal) <= 0.
            {
                return false;
            }
            let winding = (st(b) - st(a)).perp_dot(st(c) - st(a));
            if winding == 0. || k > 0 && winding.signum() != sign {
                return false;
            }
            sign = winding.signum();
        }
        true
    };
    for i in 0..m.indices.len() {
        let j = t.twin[i] as usize;
        let (a, b) = (i / 3, j / 3);
        if i > j || center[a] != NONE || center[b] != NONE {
            continue;
        }
        if paired {
            if i % 6 != 2 {
                continue;
            }
            if j != i + 1 {
                return Err("invalid Catmull-Clark child pair".into());
            }
        } else if geom[a].dot(geom[b]) < 1. - 1e-6 || !diagonal_valid(i, j, geom[a]) {
            continue;
        }
        let n = (geom[a] + geom[b]).try_normalize().ok_or("folded quad")?;
        geom[a] = n;
        geom[b] = n;
        diagonal[i] = true;
        diagonal[j] = true;
        center[a] = points.len() as u32;
        center[b] = center[a];
        points.push((p(i) + p(j) + p(prev(i)) + p(prev(j))) * 0.25);
        texture[a] = (st(i) + st(j) + st(prev(i)) + st(prev(j))) * 0.25;
        texture[b] = texture[a];
    }
    for (f, id) in center.iter_mut().enumerate() {
        if *id != NONE {
            continue;
        }
        let a = f * 3;
        *id = points.len() as u32;
        points.push((p(a) + p(a + 1) + p(a + 2)) / 3.);
        texture[f] = (st(a) + st(a + 1) + st(a + 2)) / 3.;
    }
    if diagonal.iter().filter(|&&v| !v).count() * 2 > limit {
        return Err(
            "Catmull-Clark exceeds 2M scene triangles, reduce levels or remove objects".into(),
        );
    }
    Ok(Cage {
        diagonal,
        center,
        texture,
    })
}

fn subdivide(m: &Mesh, crease: f32, cat: Option<bool>, limit: usize) -> Res<Mesh> {
    let t = Topology::read(m)?;
    let point = |h: usize| t.weld[m.indices[h] as usize] as usize;
    let phases = t.twin.len();
    let threshold = crease.to_radians().cos().min(1. - 1e-6);
    let mut geom: Vec<_> = m
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| {
            let [a, b, c] = tri.map(|i| pos(m, i));
            (b - a).cross(c - a).normalize()
        })
        .collect();
    let mut points = Vec::new();
    let cage = cat
        .map(|paired| cage(m, &t, &mut geom, &mut points, paired, limit))
        .transpose()?;
    let diagonal = |h: usize| cage.as_ref().is_some_and(|g| g.diagonal[h]);
    let sharp = |h: usize| {
        !diagonal(h) && crease < 180. && geom[h / 3].dot(geom[t.twin[h] as usize / 3]) < threshold
    };
    let mut ring: Vec<_> = (0..t.points.len()).map(|_| Stencil::default()).collect();
    for i in 0..phases {
        if diagonal(i) {
            continue;
        }
        let s = &mut ring[point(i)];
        if let Some(g) = &cage {
            s.sum += points[g.center[i / 3] as usize]
        }
        let q = t.points[point(next(i))];
        s.sum += q;
        s.count += 1;
        if sharp(i) {
            s.sharp_sum += q;
            s.sharp_count += 1
        }
    }
    // Each smooth fan has one point and normal. UV cuts share the normal but
    // carry distinct render vertices. A hard edge additionally splits fans.
    let mut even = vec![NONE; phases];
    let mut stack = Vec::new();
    for i in 0..phases {
        if even[i] != NONE {
            continue;
        }
        let p = point(i);
        let group = points.len() as u32;
        let s = &ring[p];
        let old = t.points[p];
        points.push(if cage.is_some() && s.sharp_count < 2 {
            // (F + 2R + (n-3)P) / n, R is the mean edge midpoint.
            let n = s.count as f32;
            old * ((n - 2.) / n) + s.sum / (n * n)
        } else {
            s.smooth(old)
        });
        stack.push(i);
        while let Some(h) = stack.pop() {
            if even[h] != NONE {
                continue;
            }
            even[h] = group;
            if !sharp(h) {
                stack.push(next(t.twin[h] as usize))
            }
            if !sharp(prev(h)) {
                stack.push(t.twin[prev(h)] as usize)
            }
        }
    }
    drop(ring);
    let mut odd = vec![NONE; phases];
    for i in 0..phases {
        if diagonal(i) || odd[i] != NONE {
            continue;
        }
        let j = t.twin[i] as usize;
        let endpoints = t.points[point(i)] + t.points[point(next(i))];
        odd[i] = points.len() as u32;
        points.push(if sharp(i) {
            endpoints * 0.5
        } else {
            odd[j] = odd[i];
            if let Some(g) = &cage {
                (endpoints + points[g.center[i / 3] as usize] + points[g.center[j / 3] as usize])
                    * 0.25
            } else {
                endpoints * 0.375 + (t.points[point(prev(i))] + t.points[point(prev(j))]) * 0.125
            }
        });
    }

    protect_orientation(m, &t, &even, &odd, cage.as_ref(), &geom, &mut points)?;
    let mut sums = vec![Vec3::ZERO; points.len()];
    let mut out = Mesh {
        indices: Vec::with_capacity(phases * 4),
        ..Mesh::default()
    };
    let mut slots = HashMap::new();
    let mut group = Vec::new();
    let mut emit = |tri: [(u32, Vec2); 3], i: usize, old_sign: f32| -> Res<()> {
        let [u, v, w] = tri.map(|(_, tex)| tex);
        let det = (v - u).perp_dot(w - u);
        if det == 0. || det.signum() != old_sign.signum() {
            return Err("subdivision collapsed a UV triangle, reduce levels or tile offset".into());
        }
        let p = tri.map(|(id, _)| points[id as usize]);
        let n = (p[1] - p[0])
            .cross(p[2] - p[0])
            .try_normalize()
            .ok_or("subdivision collapsed a triangle")?;
        if n.dot(geom[i / 3]) <= 0. {
            return Err("subdivision flipped a face, use a smaller crease angle".into());
        }
        for k in 0..3 {
            let (id, tex) = tri[k];
            sums[id as usize] += weighted(n, p[(k + 1) % 3] - p[k], p[(k + 2) % 3] - p[k]);
            let index = *slots.entry((id, key(tex.into()))).or_insert_with(|| {
                group.push(id);
                out.positions.push(p[k].into());
                out.uvs.push(tex.into());
                (out.positions.len() - 1) as u32
            });
            out.indices.push(index);
        }
        Ok(())
    };
    let midpoint = |j: usize| {
        (
            odd[j],
            (uv(m, m.indices[j]) + uv(m, m.indices[next(j)])) * 0.5,
        )
    };
    if let Some(g) = &cage {
        for i in 0..phases {
            if diagonal(i) {
                continue;
            }
            let j = g.before(i, &t);
            let a = (even[i], uv(m, m.indices[i]));
            let b = midpoint(i);
            let d = midpoint(j);
            let c = (g.center[i / 3], g.texture[i / 3]);
            let sign = (b.1 - a.1).perp_dot(d.1 - a.1);
            emit([a, b, c], i, sign)?;
            emit([a, c, d], i, sign)?;
        }
    } else {
        for i in (0..phases).step_by(3) {
            let [a, b, c] = [i, i + 1, i + 2].map(|j| (even[j], uv(m, m.indices[j])));
            let [x, y, z] = [i, i + 1, i + 2].map(midpoint);
            let old_sign = (b.1 - a.1).perp_dot(c.1 - a.1);
            for tri in [[a, x, z], [b, y, x], [c, z, y], [x, y, z]] {
                emit(tri, i, old_sign)?
            }
        }
    }
    for g in group {
        out.normals.push(
            sums[g as usize]
                .try_normalize()
                .ok_or("ambiguous normals after subdivision")?
                .into(),
        )
    }
    Ok(out)
}

// Sum of squared distances to the incident planes. The homogeneous
// symmetric matrix only needs ten coefficients. Double precision avoids
// cancellation for small parts placed away from the mesh origin.
#[derive(Default, Clone, Copy)]
struct Quadric([f64; 10]);
impl Quadric {
    fn plane(n: DVec3, p: DVec3) -> Self {
        let [a, b, c] = n.to_array();
        let d = -p.dot(n);
        Self([
            a * a,
            a * b,
            a * c,
            a * d,
            b * b,
            b * c,
            b * d,
            c * c,
            c * d,
            d * d,
        ])
    }
    fn add(&mut self, q: Self) {
        for (dst, v) in self.0.iter_mut().zip(q.0) {
            *dst += v
        }
    }
    fn error(self, p: Vec3) -> f64 {
        let [a, b, c, d, e, f, g, h, i, j] = self.0;
        let [x, y, z] = p.as_dvec3().to_array();
        (a * x * x
            + e * y * y
            + h * z * z
            + j
            + 2. * (x * (b * y + c * z + d) + y * (f * z + g) + z * i))
            .max(0.)
    }
}

fn same(m: &Mesh, a: u32, b: u32) -> bool {
    a == b
        || (m.uvs[a as usize] == m.uvs[b as usize]
            && m.normals[a as usize] == m.normals[b as usize])
}

fn moved(m: &Mesh, pairs: &[(u32, u32); 2], v: u32) -> Option<u32> {
    let found = pairs.iter().find(|&&(old, _)| same(m, v, old));
    found.map(|pair| pair.1)
}
/// For each point of a thin closed skin the one on its other side. Empty if
/// this is no skin, or its sides have points at different places.
pub(crate) fn twins(m: &Mesh, points: &[Vec3], weld: &[u32]) -> Vec<u32> {
    let mut normals = vec![Vec3::ZERO; points.len()];
    let (mut area, mut volume) = (0f64, 0f64);
    for t in m.indices.as_chunks::<3>().0 {
        let ids = t.map(|i| weld[i as usize] as usize);
        let [a, b, c] = ids.map(|i| points[i]);
        let n = (b - a).cross(c - a);
        for i in ids {
            normals[i] += n;
        }
        area += f64::from(n.length());
        volume += f64::from(a.dot(b.cross(c)));
    }
    let depth = (volume.abs() / 6. * 2. / (area / 2.)) as f32;
    if !(depth > 0. && depth.is_finite()) {
        return vec![];
    }
    let reach = 2. * depth;
    let cell = |p: Vec3| (p / reach).floor().as_ivec3();
    let mut cells: HashMap<glam::IVec3, Vec<u32>> = HashMap::new();
    for (i, p) in points.iter().enumerate() {
        cells.entry(cell(*p)).or_default().push(i as u32);
    }
    normals.iter_mut().for_each(|n| *n = n.normalize_or_zero());
    let nearest = |i: usize| {
        let goal = points[i] - normals[i] * depth;
        let home = cell(goal);
        let mut best = (0.6 * depth, NONE);
        for k in 0..27 {
            let near = home + glam::ivec3(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1);
            for &j in cells.get(&near).into_iter().flatten() {
                let d = points[j as usize].distance(goal);
                if d < best.0 && normals[i].dot(normals[j as usize]) < -0.3 {
                    best = (d, j);
                }
            }
        }
        best.1
    };
    let mut out: Vec<u32> = (0..points.len()).map(nearest).collect();
    let mutual = |i: usize| out[i] != NONE && out[out[i] as usize] == i as u32;
    let single: Vec<usize> = (0..out.len()).filter(|&i| !mutual(i)).collect();
    if single.len() * 8 > out.len() {
        return vec![];
    }
    for i in single {
        out[i] = NONE;
    }
    out
}

struct Reducer<'a> {
    mesh: &'a Mesh,
    idx: Vec<u32>,
    points: Vec<Vec3>,
    weld: Vec<u32>,
    rings: Vec<Vec<usize>>,
    metric: Vec<Quadric>,
    faces: usize,
    /// Triangles that only close a hole and do not count.
    spare: usize,
    /// The point across the thickness of cloth and other thin skins.
    across: Vec<u32>,
}
impl<'a> Reducer<'a> {
    fn new(mesh: &'a Mesh, t: Topology) -> Self {
        let mut rings = vec![vec![]; t.points.len()];
        let mut metric = vec![Quadric::default(); t.points.len()];
        for (i, face) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = face.map(|v| pos(mesh, v).as_dvec3());
            let q = Quadric::plane((b - a).cross(c - a).normalize(), a);
            for (j, &v) in face.iter().enumerate() {
                let p = t.weld[v as usize] as usize;
                rings[p].push(3 * i + j);
                metric[p].add(q);
            }
        }
        Self {
            mesh,
            idx: mesh.indices.clone(),
            points: t.points,
            weld: t.weld,
            rings,
            metric,
            faces: mesh.indices.len() / 3,
            spare: 0,
            across: vec![],
        }
    }
    /// Both sides of a skin lose the same points, or one would show through
    /// the other where a fold turns.
    fn pair(&mut self) {
        self.across = twins(self.mesh, &self.points, &self.weld);
    }
    /// Collapse an edge, with the one across a thin skin.
    fn collapse_pair(&mut self, a: usize, b: usize, claimed: &mut [bool]) -> bool {
        let over = |p: usize| self.across.get(p).map_or(NONE, |&q| q);
        let (c, d) = (over(a), over(b));
        if c == NONE && d == NONE {
            return self.collapse(a, b);
        }
        // Neither across the rim nor from a paired point to a single one.
        if c == NONE || d == NONE || c == b as u32 || c == d {
            return false;
        }
        let (c, d) = (c as usize, d as usize);
        if claimed[c] || claimed[d] || self.plan(c, d).is_none() || !self.collapse(a, b) {
            return false;
        }
        if self.collapse(c, d) {
            (claimed[c], claimed[d]) = (true, true);
        } else {
            for p in [a, b, c, d] {
                self.across[p] = NONE;
            }
        }
        true
    }
    fn point(&self, h: usize) -> usize {
        self.weld[self.idx[h] as usize] as usize
    }
    fn score(&self, h: usize) -> [(f32, u32, u32); 2] {
        let a = self.point(h);
        let b = self.point(next(h));
        let d = self.points[a].distance_squared(self.points[b]);
        let attr =
            normal(self.mesh, self.idx[h]).distance_squared(normal(self.mesh, self.idx[next(h)]));
        let st = uv(self.mesh, self.idx[h]).distance_squared(uv(self.mesh, self.idx[next(h)]));
        // Favor short edges in low-curvature regions and coarse texel areas,
        // including the planar case whose plane error alone is always zero.
        let detail = d * (0.0005 + 0.025 * attr + 0.008 * st.min(1.0));
        let ab = self.metric[a].error(self.points[b]);
        let ba = self.metric[b].error(self.points[a]);
        // Rank the two directions separately. If a low-cost move is blocked
        // by a seam, its reverse can still be very expensive.
        [
            (ab as f32 + detail, a as u32, b as u32),
            (ba as f32 + detail, b as u32, a as u32),
        ]
    }
    fn valid_face(&self, h: usize, target: u32) -> bool {
        let m = self.mesh;
        let a = self.idx[h];
        let b = self.idx[next(h)];
        let c = self.idx[prev(h)];
        let e = pos(m, c) - pos(m, b);
        let old = e.cross(pos(m, a) - pos(m, b));
        let new = e.cross(pos(m, target) - pos(m, b));
        let l0 = old.length();
        let l1 = new.length();
        if l1 == 0.
            || !l1.is_finite()
            || old.dot(new) <= 0.20 * l0 * l1
            || new.dot(normal(m, target) + normal(m, b) + normal(m, c)) <= 0.
        {
            return false;
        }
        // Do not create slivers even if a profile is nearly coplanar.
        let shape = e
            .length_squared()
            .max(pos(m, target).distance_squared(pos(m, b)))
            .max(pos(m, target).distance_squared(pos(m, c)));
        if l1 < shape * 0.001 {
            return false;
        }
        let edge = uv(m, c) - uv(m, b);
        let d0 = edge.perp_dot(uv(m, a) - uv(m, b));
        let d1 = edge.perp_dot(uv(m, target) - uv(m, b));
        if d1 == 0. || d1.signum() != d0.signum() || !d1.is_finite() {
            return false;
        }
        // Preserve local texel density as well as orientation.
        let stretch = (d1 / d0) * (l0 / l1);
        (0.33333334..=3.).contains(&stretch)
    }
    /// The corners an edge may collapse to, without a fold, tear or smear.
    fn plan(&self, a: usize, b: usize) -> Option<[(u32, u32); 2]> {
        let origin = &self.rings[a];
        let dest = &self.rings[b];
        if origin.len() > 1024 || dest.len() > 1024 {
            return None;
        }
        let mut pairs = [(NONE, NONE); 2];
        for &i in origin {
            let j = next(i);
            let k = prev(i);
            if self.point(j) == b {
                if self.rings[self.point(k)].len() <= 3 {
                    return None;
                }
                pairs[0] = (self.idx[i], self.idx[j]);
            }
            if self.point(k) == b {
                if self.rings[self.point(j)].len() <= 3 {
                    return None;
                }
                pairs[1] = (self.idx[i], self.idx[k]);
            }
        }
        if pairs[0].0 == NONE || pairs[1].0 == NONE {
            return None;
        }
        if same(self.mesh, pairs[0].0, pairs[1].0) != same(self.mesh, pairs[0].1, pairs[1].1) {
            return None;
        }
        // A closed triangular mesh may only collapse an edge whose link
        // intersects in its two opposite vertices. Check against current rings.
        let mut common = 0;
        for &i in origin {
            let c = self.point(next(i));
            if dest.iter().any(|&h| self.point(next(h)) == c) {
                common += 1;
                if common > 2 {
                    return None;
                }
            }
        }
        if common != 2 {
            return None;
        }
        let m = self.mesh;
        let remap = |v: u32| moved(m, &pairs, v);
        for &i in origin {
            if self.point(next(i)) == b || self.point(prev(i)) == b {
                continue;
            }
            let target = remap(self.idx[i])?;
            if !self.valid_face(i, target) {
                return None;
            }
        }
        Some(pairs)
    }
    fn collapse(&mut self, a: usize, b: usize) -> bool {
        let Some(pairs) = self.plan(a, b) else {
            return false;
        };
        let m = self.mesh;
        let remap = |v: u32| moved(m, &pairs, v);
        for h in std::mem::take(&mut self.rings[a]) {
            let j = next(h);
            let k = prev(h);
            if self.point(j) == b || self.point(k) == b {
                for x in [j, k] {
                    let p = self.point(x);
                    let ring = &mut self.rings[p];
                    let i = ring.iter().position(|&idx| idx == x).unwrap();
                    ring.swap_remove(i);
                }
                self.idx[h] = NONE;
                self.idx[j] = NONE;
                self.idx[k] = NONE;
                self.faces -= 1;
            } else {
                self.idx[h] = remap(self.idx[h]).unwrap();
                self.rings[b].push(h);
            }
        }
        let q = self.metric[a];
        self.metric[b].add(q);
        true
    }
    fn reduce(&mut self, target: usize, importance: Option<&[f32]>) -> Res<()> {
        let mut queue = Vec::with_capacity(self.idx.len());
        let mut claimed = vec![false; self.points.len()];
        for _ in 0..64 {
            if self.faces <= target {
                return Ok(());
            }
            let count = self.faces;
            crate::operation::checkpoint()?;
            queue.clear();
            claimed.fill(false);
            for h in 0..self.idx.len() {
                if self.idx[h] != NONE && self.point(h) < self.point(next(h)) {
                    let scores = self.score(h);
                    if let Some(priority) = importance {
                        for (score, from, to) in scores {
                            let weight = priority[from as usize];
                            if weight.is_finite() {
                                queue.push((score * weight, from, to));
                            }
                        }
                    } else {
                        queue.extend(scores)
                    }
                }
            }
            queue.sort_unstable_by(|a, b| {
                a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2))
            });
            for &(_, a, b) in &queue {
                let (a, b) = (a as usize, b as usize);
                if claimed[a] || claimed[b] {
                    continue;
                }
                if self.collapse_pair(a, b, &mut claimed) {
                    claimed[a] = true;
                    claimed[b] = true;
                    if self.faces <= target {
                        return Ok(());
                    }
                    // Refresh priorities before spending the budget on a
                    // high-cost feature while low-error neighbors are claimed.
                    if (count - self.faces) * 3 >= count {
                        break;
                    }
                }
            }
            if self.faces == count {
                break;
            }
        }
        Err(format!(
            "seam or topology constraints stopped at {} triangles (target {}), choose a higher target, or budget ID {}, which always fits",
            self.faces - self.spare,
            target - self.spare,
            target - self.spare,
        ))
    }
    fn finish(self, polish: bool) -> Res<Mesh> {
        let mut out = Mesh {
            indices: Vec::with_capacity(self.faces * 3),
            ..Mesh::default()
        };
        let mut slots = HashMap::new();
        for i in self.idx {
            if i == NONE {
                continue;
            }
            let n = normal(self.mesh, i);
            let tex = uv(self.mesh, i);
            let index = *slots
                .entry((self.weld[i as usize], key(tex.into()), key(n.into())))
                .or_insert_with(|| {
                    out.positions.push(self.mesh.positions[i as usize]);
                    out.uvs.push(tex.into());
                    out.normals.push(n.into());
                    (out.positions.len() - 1) as u32
                });
            out.indices.push(index);
        }
        let t = Topology::read(&out)?;
        if polish {
            polish_normals(&mut out, &t)
        }
        Ok(out)
    }
}

fn polish_normals(m: &mut Mesh, t: &Topology) {
    // Preserve intentional normal breaks, but avoid introducing new normal
    // breaks at UV seams. No tangent relaxation or geometric drift here.
    let mut sums = HashMap::new();
    for face in m.indices.as_chunks::<3>().0 {
        let p = face.map(|i| pos(m, i));
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
        for j in 0..3 {
            let i = face[j] as usize;
            let sum = sums
                .entry((t.weld[i], key(m.normals[i])))
                .or_insert(Vec3::ZERO);
            *sum += weighted(n, p[(j + 1) % 3] - p[j], p[(j + 2) % 3] - p[j]);
        }
    }
    for (i, n) in m.normals.iter_mut().enumerate() {
        let old = Vec3::from(*n);
        if let Some(avg) = sums[&(t.weld[i], key(*n))].try_normalize()
            && avg.dot(old) > 0.5
        {
            *n = old.lerp(avg, 0.35).normalize().into()
        }
    }
}

/// Slivers left by a cut can collapse to a line on the texture page. Give each
/// a tiny place of its own beside its first corner, or nothing if all is well.
pub(crate) fn spread_slivers(m: &Mesh) -> Option<Mesh> {
    const SIDE: f32 = 1. / 65536.;
    let mut out: Option<Mesh> = None;
    let mut found = 0;
    for (f, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
        let [a, b, c] = t.map(|i| Vec2::from(m.uvs[i as usize]));
        let area = (b - a).perp_dot(c - a);
        if area != 0. && area.is_finite() {
            continue;
        }
        found += 1;
        let out = out.get_or_insert_with(|| m.clone());
        let a = if a.is_finite() { a } else { Vec2::ZERO };
        // Toward the middle of the page, so it never leaves it.
        let x = if a.x > 0.5 { -SIDE } else { SIDE };
        let y = if a.y > 0.5 { -SIDE } else { SIDE };
        let (b, c) = if x * y > 0. {
            (Vec2::new(0., y), Vec2::new(x, 0.))
        } else {
            (Vec2::new(x, 0.), Vec2::new(0., y))
        };
        for (k, uv) in [a, a + b, a + c].into_iter().enumerate() {
            let i = t[k] as usize;
            out.indices[3 * f + k] = out.positions.len() as u32;
            out.positions.push(m.positions[i]);
            out.normals.push(m.normals[i]);
            out.uvs.push(uv.into());
        }
    }
    // A page that is flat all over is a mistake to report.
    out.filter(|m| found * 150 <= m.indices.len())
}

const OPEN: &str = "optimization requires a closed mesh";

/// An open mesh with a lid over every hole, one fan each, for the time of
/// the work.
struct Lidded {
    closed: Mesh,
    /// The points round the holes.
    rim: std::collections::HashSet<[u32; 3]>,
    /// The middle of every lid.
    middles: Vec<[u32; 3]>,
}
fn lidded(m: &Mesh) -> Res<Lidded> {
    let at = |i: u32| key(m.positions[i as usize]);
    let mut open: HashMap<[[u32; 3]; 2], (u32, u32)> = HashMap::new();
    for t in m.indices.as_chunks::<3>().0 {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            if open.remove(&[at(b), at(a)]).is_none() {
                open.insert([at(a), at(b)], (a, b));
            }
        }
    }
    // Leaves and cards are nothing but rim.
    if open.len() * 12 > m.indices.len() {
        return Err(OPEN.into());
    }
    // The rim runs against the triangles beside it.
    let mut after: HashMap<[u32; 3], (u32, u32)> = HashMap::new();
    for (a, b) in open.into_values() {
        if after.insert(at(b), (b, a)).is_some() {
            return Err("two holes of the mesh meet in one point".into());
        }
    }
    let rim = after.keys().copied().collect();
    let (mut out, mut middles) = (m.clone(), vec![]);
    let mut starts: Vec<_> = after.keys().copied().collect();
    starts.sort_unstable();
    for start in starts {
        let (mut ring, mut k) = (vec![], start);
        while let Some((a, b)) = after.remove(&k) {
            ring.push((pos(m, a), pos(m, b)));
            k = at(b);
        }
        if ring.is_empty() {
            continue;
        }
        let middle = ring.iter().map(|r| r.0).sum::<Vec3>() / ring.len() as f32;
        let up: Vec3 = ring
            .iter()
            .map(|r| (r.0 - middle).cross(r.1 - middle))
            .sum();
        let wide = ring.iter().map(|r| r.0.distance(middle)).fold(0., f32::max);
        let middle = middle + up.normalize_or(Vec3::Z) * (0.37 * wide);
        middles.push(key(middle.to_array()));
        for (a, b) in ring {
            let n = (a - middle).cross(b - middle).normalize_or(Vec3::Z);
            for (p, uv) in [(middle, [0., 0.]), (a, [1., 0.]), (b, [0., 1.])] {
                out.indices.push(out.positions.len() as u32);
                out.positions.push(p.into());
                out.normals.push(n.into());
                out.uvs.push(uv);
            }
        }
    }
    Ok(Lidded {
        closed: out,
        rim,
        middles,
    })
}

/// Fewer triangles for a mesh with holes, whose rims stay as they are.
fn thin_open(m: &Mesh, target: usize, polish: bool, importance: Option<&[f32]>) -> Res<Mesh> {
    let Lidded {
        closed,
        rim,
        middles,
    } = lidded(m)?;
    let t = Topology::read(&closed)?;
    let mut priority = vec![1f32; t.points.len()];
    for (v, &p) in t.weld.iter().enumerate() {
        let k = key(closed.positions[v]);
        let own = &mut priority[p as usize];
        *own = match rim.contains(&k) || middles.contains(&k) {
            true => f32::INFINITY,
            false => own.max(importance.and_then(|i| i.get(v)).map_or(1., |i| *i)),
        };
    }
    let spare = (closed.indices.len() - m.indices.len()) / 3;
    let mut reducer = Reducer::new(&closed, t);
    reducer.spare = spare;
    reducer.reduce(target + spare, Some(&priority))?;
    let mut all = reducer.finish(polish)?;
    // Off with the lids and what only they used.
    let faces = std::mem::take(&mut all.indices);
    let mut place = vec![NONE; all.positions.len()];
    let mut out = Mesh::default();
    for f in faces.as_chunks::<3>().0 {
        if f.iter()
            .any(|&i| middles.contains(&key(all.positions[i as usize])))
        {
            continue;
        }
        for &i in f {
            let i = i as usize;
            if place[i] == NONE {
                place[i] = out.positions.len() as u32;
                out.positions.push(all.positions[i]);
                out.normals.push(all.normals[i]);
                out.uvs.push(all.uvs[i]);
            }
            out.indices.push(place[i]);
        }
    }
    Ok(out)
}

fn simplify(m: &Mesh, target: usize, polish: bool) -> Res<Cow<'_, Mesh>> {
    if let Some(spread) = spread_slivers(m) {
        return simplify(&spread, target, polish).map(|m| Cow::Owned(m.into_owned()));
    }
    let t = Topology::read(m);
    if t.as_ref().is_err_and(|e| e == OPEN) {
        if m.indices.len() / 3 <= target {
            return Ok(Cow::Borrowed(m));
        }
        return thin_open(m, target, polish, None).map(Cow::Owned);
    }
    let t = t?;
    if m.indices.len() / 3 <= target {
        return Ok(Cow::Borrowed(m));
    }
    let mut reducer = Reducer::new(m, t);
    reducer.reduce(target, None)?;
    reducer.finish(polish).map(Cow::Owned)
}

/// Whether this came from `sheet`, whose sides lie mirrored on the page.
pub(crate) fn sheet(m: &Mesh) -> bool {
    let key = |x: f32, y: f32| ((x * 4096.).round() as i32, (y * 4096.).round() as i32);
    let page: std::collections::HashSet<_> = m.uvs.iter().map(|uv| key(uv[0], uv[1])).collect();
    let sides = m.uvs.iter().filter(|uv| uv[1] >= 0.0599);
    let (mut all, mut found) = (0, 0);
    for uv in sides {
        all += 1;
        found += usize::from(page.contains(&key(2.02 * 0.495 - uv[0], uv[1])));
    }
    all > 7 && found * 20 > all * 19
}

/// Fewer triangles for cloth and other thin skins, whose sides stay apart.
pub(crate) fn thinned(m: &Mesh, target: usize, polish: bool) -> Res<Mesh> {
    if let Some(spread) = spread_slivers(m) {
        return thinned(&spread, target, polish);
    }
    let t = Topology::read(m);
    if t.as_ref().is_err_and(|e| e == OPEN) && m.indices.len() / 3 > target {
        return thin_open(m, target, polish, None);
    }
    let t = t?;
    if m.indices.len() / 3 <= target {
        return Ok(m.clone());
    }
    let mut reducer = Reducer::new(m, t);
    reducer.pair();
    reducer.reduce(target, None)?;
    reducer.finish(polish)
}

/// Importance is supplied per render vertex. A seam is indivisible in
/// topological space so the strongest request wins at each welded point.
pub(crate) fn guided(m: &Mesh, target: usize, importance: &[f32]) -> Res<Mesh> {
    let t = Topology::read(m);
    if importance.len() != m.positions.len() {
        return Err("one priority per vertex required".into());
    }
    if t.as_ref().is_err_and(|e| e == OPEN) {
        return thin_open(m, target, false, Some(importance));
    }
    let t = t?;
    let mut priority = vec![1f32; t.points.len()];
    for (&index, &value) in t.weld.iter().zip(importance) {
        let p = &mut priority[index as usize];
        *p = p.max(value);
    }
    let mut reducer = Reducer::new(m, t);
    reducer.reduce(target, Some(&priority))?;
    reducer.finish(false)
}
