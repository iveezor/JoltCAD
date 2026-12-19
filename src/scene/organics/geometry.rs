//! Shared solid builders. Render vertices at hard and UV seams stay distinct.
//! Connectivity tests and displacement use geometric (position-welded) points.
use super::*;
use glam::Vec2;

pub(super) type Skin = ([u8; 4], [f32; 4]);
pub(super) type Weights = Vec<Skin>;
pub(super) type Point = [u32; 3];

pub(super) fn mix_skin<const N: usize>(inputs: [(Skin, f32); N]) -> Skin {
    const { assert!(N > 0 && N <= 3) };
    // Accumulate common bones *before* reducing to four influences.
    let mut joints = [(0u8, 0f32); 12];
    let mut count = 0;
    for ((indices, weights), amount) in inputs {
        for (j, w) in indices.into_iter().zip(weights) {
            let value = amount * w;
            if j == 0 || value <= 0. {
                continue;
            }
            let k = joints[..count]
                .iter()
                .position(|p| p.0 == j)
                .unwrap_or(count);
            joints[k].0 = j;
            joints[k].1 += value;
            count += usize::from(k == count);
        }
    }
    joints[..count].sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let sum = joints[..4].iter().map(|p| p.1).sum::<f32>();
    (
        [0, 1, 2, 3].map(|i| joints[i].0),
        [0, 1, 2, 3].map(|i| joints[i].1 / sum.max(f32::MIN_POSITIVE)),
    )
}

pub(super) fn skin(s: &Scene, name: &str) -> Res<Option<Weights>> {
    let draw = s.get(name)?.draw(s);
    Ok(s.rig.surface_weights(name, &draw))
}

pub(super) fn uniform_skin(s: &Scene, name: &str, err: &str) -> Res<Option<Skin>> {
    let Some(weights) = skin(s, name)? else {
        return Ok(None);
    };
    let &w = weights.first().ok_or("empty skin")?;
    if !weights.iter().all(|v| *v == w) {
        return Err(err.into());
    }
    Ok(Some(w))
}

// Never restore a saved automatic binding over a newly painted or rebound
// object. Check the effective assignments, including split corrective masks.
pub(super) fn skin_stamp(s: &Scene, host: &str) -> Res<Option<u64>> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let d = s.get(host)?.draw(s);
    let Some(weights) = s.rig.surface_weights(host, &d) else {
        return Ok(None);
    };
    let mut h = DefaultHasher::new();
    s.rig.fx_rigid_joint(host).hash(&mut h);
    s.rig.has_pins(host).hash(&mut h);
    s.rig.corrective_masks(host, &d).hash(&mut h);
    for (ids, values) in weights {
        ids.hash(&mut h);
        values.map(crate::parse::f32_key).hash(&mut h);
    }
    Ok(Some(h.finish()))
}

pub(super) fn skin_for_joint(s: &Scene, name: &str) -> Res<Skin> {
    let id = s.rig.deform_joint(name)?;
    Ok(([id as u8, 0, 0, 0], [1., 0., 0., 0.]))
}

pub(super) fn source<'a>(s: &'a Scene, name: &str) -> Res<&'a Object> {
    let o = s.get(name)?;
    if o.tris() > MAX_SURFACE || o.mesh.positions.len() > 3 * MAX_SURFACE || o.tris() == 0 {
        return Err(format!("{name} needs 1..{MAX_SURFACE} surface triangles"));
    }
    Ok(o)
}

/// Apply an affine transform with finite/invertible validation, M^{-T} normal
/// transform (never double-flipping normals on det < 0), and winding flip.
pub(super) fn transform_mesh(m: &mut Mesh, matrix: Mat4, label: &str) -> Res<()> {
    let inverse = matrix.inverse();
    if !matrix.is_finite() || !inverse.is_finite() {
        return Err("invalid surface transform".into());
    }
    if matrix == Mat4::IDENTITY {
        return Ok(());
    }
    let n = inverse.transpose();
    for p in &mut m.positions {
        *p = matrix.transform_point3((*p).into()).into();
    }
    for v in &mut m.normals {
        *v = unit(n.transform_vector3((*v).into()), label)?.into();
    }
    if matrix.determinant() < 0. {
        for tri in m.indices.as_chunks_mut::<3>().0 {
            tri.swap(1, 2);
        }
    }
    Ok(())
}

pub(super) fn world(draw: &Draw) -> Res<Mesh> {
    let mut m = (*draw.mesh).clone();
    transform_mesh(&mut m, draw.matrix, "surface normal")?;
    check_positions(&m)?;
    Ok(m)
}

pub(super) fn world_source(s: &Scene, name: &str) -> Res<Mesh> {
    world(&source(s, name)?.draw(s))
}

/// A valid local mesh can still collapse at a distant pivot or tiny scale.
pub(super) fn check_world(s: &Scene, name: &str) -> Res<()> {
    let d = source(s, name)?.draw(s);
    if d.matrix != Mat4::IDENTITY {
        let positions = d
            .mesh
            .positions
            .iter()
            .map(|&p| d.matrix.transform_point3(p.into()).to_array())
            .collect::<Vec<_>>();
        if !d.matrix.inverse().is_finite() || positions.iter().any(|&p| !valid(p.into())) {
            return Err("assembly exceeds world coordinate range".into());
        }
        rig::check_rest_faces(&d.mesh.indices, &positions)?;
    }
    Ok(())
}

pub(super) fn check_positions(m: &Mesh) -> Res<()> {
    if m.positions.is_empty() || m.positions.iter().any(|&p| !valid(Vec3::from(p))) {
        return Err("surface vertices must be finite and within ±1e6 m".into());
    }
    rig::check_rest_faces(&m.indices, &m.positions)
}

pub(super) fn validate(m: &Mesh) -> Res<()> {
    if m.indices.is_empty()
        || m.indices.len() > 3 * MAX_SURFACE
        || m.positions.len() > 3 * MAX_SURFACE
        || m.positions.len() != m.normals.len()
        || m.positions.len() != m.uvs.len()
        || m.normals.iter().any(|&n| !Vec3::from(n).is_normalized())
        || m.uvs
            .iter()
            .flatten()
            .any(|v| !v.is_finite() || v.abs() > 1e8)
    {
        return Err(format!(
            "invalid surface attributes or over {MAX_SURFACE} triangles"
        ));
    }
    check_positions(m)?;
    let [edges, flat, uv] = surface::audit(m);
    if [edges, flat, uv] != [0; 3] {
        return Err(format!(
            "organic solid rejected, edges={edges} collapsed={flat} uv0={uv}"
        ));
    }
    Ok(())
}

pub(super) fn signed_volume(m: &Mesh) -> f64 {
    let Some(&first) = m.positions.first() else {
        return 0.;
    };
    let origin = Vec3::from(first).as_dvec3();
    m.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| Vec3::from(m.positions[i as usize]).as_dvec3() - origin);
            a.dot(b.cross(c))
        })
        .sum::<f64>()
        / 6.
}

pub(super) fn bounds(m: &Mesh) -> (Vec3, Vec3) {
    m.bounds(None)
        .unwrap_or((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)))
}

pub(super) fn points(m: &Mesh, tri: [u32; 3]) -> [Vec3; 3] {
    tri.map(|i| Vec3::from(m.positions[i as usize]))
}

pub(super) fn area([a, b, c]: [Vec3; 3]) -> Vec3 {
    (b - a).cross(c - a)
}

pub(super) fn edge_key(m: &Mesh, a: u32, b: u32) -> [Point; 2] {
    let mut k = [a, b].map(|i| surface::key(m.positions[i as usize]));
    k.sort_unstable();
    k
}

pub(super) fn weld_indices(m: &Mesh) -> Vec<usize> {
    let mut lookup = HashMap::with_capacity(m.positions.len());
    m.positions
        .iter()
        .enumerate()
        .map(|(i, &p)| *lookup.entry(surface::key(p)).or_insert(i))
        .collect()
}

pub(super) fn corner_angle_normal(p: [Vec3; 3], k: usize, face_normal: Vec3) -> Vec3 {
    let a = p[(k + 1) % 3] - p[k];
    let b = p[(k + 2) % 3] - p[k];
    face_normal * a.cross(b).length().atan2(a.dot(b))
}

pub(super) fn check_positions_change(
    indices: &[u32],
    before: &[[f32; 3]],
    after: &[[f32; 3]],
) -> Res<()> {
    if before.len() != after.len() {
        return Err("surface connectivity changed".into());
    }
    for (face, &t) in indices.as_chunks::<3>().0.iter().enumerate() {
        let a = area(t.map(|i| Vec3::from(before[i as usize]))).as_dvec3();
        let b = area(t.map(|i| Vec3::from(after[i as usize]))).as_dvec3();
        if !b.is_finite() || b.dot(a) <= 0. {
            return Err(format!(
                "movement would collapse or reverse face {face}, reduce strength"
            ));
        }
    }
    Ok(())
}

pub(super) fn set_normals(m: &mut Mesh) -> Res<()> {
    // Sum area vectors per render vertex. Side bands and end caps have their own splits.
    let mut normals = vec![Vec3::ZERO; m.positions.len()];
    for &t in m.indices.as_chunks::<3>().0 {
        let a = area(points(m, t));
        for i in t {
            normals[i as usize] += a;
        }
    }
    for (i, n) in normals.into_iter().enumerate() {
        m.normals[i] = unit(n, "surface normal")?.into();
    }
    Ok(())
}

#[cfg(feature = "sculpt")]
pub(super) fn adjust_normals(
    m: &mut Mesh,
    before_pos: &[[f32; 3]],
    before_nrm: &[[f32; 3]],
) -> Res<()> {
    // Use the *old* smoothing groups. Shading seams must not pull the two
    // copies of a geometric point apart or erase hard edges.
    let group = |i: usize| (surface::key(before_pos[i]), surface::key(before_nrm[i]));
    let mut touched = HashMap::new();
    for &t in m.indices.as_chunks::<3>().0 {
        if t.iter()
            .any(|&i| before_pos[i as usize] != m.positions[i as usize])
        {
            for i in t {
                touched.insert(group(i as usize), Vec3::ZERO);
            }
        }
    }
    for &t in m.indices.as_chunks::<3>().0 {
        let p = points(m, t);
        let mut face_n = None;
        for (k, &idx) in t.iter().enumerate() {
            if let Some(sum) = touched.get_mut(&group(idx as usize)) {
                let n = match face_n {
                    Some(n) => n,
                    None => {
                        let n = unit(area(p), "sculpt face")?;
                        face_n = Some(n);
                        n
                    }
                };
                *sum += corner_angle_normal(p, k, n);
            }
        }
    }
    for (i, n) in m.normals.iter_mut().enumerate() {
        if let Some(&sum) = touched.get(&group(i)) {
            *n = unit(sum, "sculpt normal")?.into();
        }
    }
    Ok(())
}

pub(super) fn vertex(m: &mut Mesh, p: Vec3, u: f32, v: f32) -> u32 {
    let i = m.positions.len() as u32;
    m.positions.push(p.into());
    m.uvs.push([u, v]);
    m.normals.push([0.; 3]);
    i
}

pub(super) fn quad(m: &mut Mesh, [a, b, c, d]: [u32; 4]) {
    m.indices.extend([a, b, c, a, c, d]);
}

pub(super) fn ring_center(row: &[Vec3]) -> Vec3 {
    row.iter().sum::<Vec3>() / row.len() as f32
}

pub(super) fn ring_normal(row: &[Vec3]) -> Vec3 {
    let p = ring_center(row);
    (0..row.len())
        .map(|i| (row[i] - p).cross(row[(i + 1) % row.len()] - p))
        .sum()
}

pub(super) fn align_ring_rotation(prev: &[Vec3], cur: &[Vec3]) -> usize {
    let n = prev.len();
    let score = |rot: usize| {
        (0..n)
            .map(|i| prev[i].distance_squared(cur[(i + rot) % n]))
            .sum::<f32>()
    };
    (0..n)
        .min_by(|&a, &b| score(a).total_cmp(&score(b)))
        .unwrap_or(0)
}

pub(super) fn ring_section(center: Vec3, u: Vec3, v: Vec3, sides: usize) -> Vec<Vec3> {
    (0..sides)
        .map(|i| {
            let (s, c) = (TAU * i as f32 / sides as f32).sin_cos();
            center + u * c + v * s
        })
        .collect()
}

pub(super) fn mask_attenuation(masks: &[Zone], p: Vec3) -> f32 {
    masks.iter().fold(1f32, |v, m| v * (1. - m.influence(p)))
}

/// Build a closed double-sided grid. 'uv' runs left-to-right then bottom-to-top,
/// and the front must point along du × dv. Return its grid index for every render
/// corner, including UV/hard-edge splits around the rim.
pub(super) fn shell(
    m: &mut Mesh,
    nx: usize,
    ny: usize,
    front: &[Vec3],
    back: &[Vec3],
) -> Res<Vec<usize>> {
    let faces = 4 * (nx * ny + nx + ny);
    if nx == 0
        || ny == 0
        || m.indices.len() / 3 + faces > MAX_SURFACE
        || front.len() != (nx + 1) * (ny + 1)
        || back.len() != front.len()
    {
        return Err("invalid or over-budget double surface".into());
    }
    let stride = nx + 1;
    let mut mapping = Vec::with_capacity(front.len() * 2 + 8 * (nx + ny));
    for (side, grid) in [front, back].into_iter().enumerate() {
        let base = m.positions.len() as u32;
        for (k, &p) in grid.iter().enumerate() {
            let (i, j) = (k % stride, k / stride);
            let u = i as f32 / nx as f32;
            vertex(
                m,
                p,
                if side == 0 { u } else { 1. - u },
                1. - j as f32 / ny as f32,
            );
            mapping.push(k);
            if i > 0 && j > 0 {
                let a = base + (k - stride - 1) as u32;
                let mut q = [a, a + 1, a + 1 + stride as u32, a + stride as u32];
                if side == 1 {
                    q.swap(1, 3)
                }
                quad(m, q);
            }
        }
    }
    let boundary = (0..nx)
        .chain((0..ny).map(|j| j * stride + nx))
        .chain((1..=nx).rev().map(|i| ny * stride + i))
        .chain((1..=ny).rev().map(|j| j * stride))
        .collect::<Vec<_>>();
    for (i, &a) in boundary.iter().enumerate() {
        let b = boundary[(i + 1) % boundary.len()];
        let q = [
            vertex(m, front[a], 0., 0.),
            vertex(m, back[a], 0., 1.),
            vertex(m, back[b], 1., 1.),
            vertex(m, front[b], 1., 0.),
        ];
        quad(m, q);
        mapping.extend([a, a, b, b]);
    }
    Ok(mapping)
}

/// A ring loft with distinct cap UVs. The optional pole positions close a
/// retopology strip with explicit fans at the artist's two chosen locations.
pub(super) fn loft(rows: &[Vec<Vec3>], poles: Option<[Vec3; 2]>) -> Res<Mesh> {
    let n = rows.first().map_or(0, Vec::len);
    if n < 3
        || rows.len() < 2
        || rows.iter().any(|r| r.len() != n)
        || rows.len() * n * 2 > MAX_SURFACE
    {
        return Err("loft needs at least two matched rings within the surface budget".into());
    }
    let mut m = Mesh::default();
    for (j, row) in rows.iter().enumerate() {
        for i in 0..=n {
            let d = vertex(
                &mut m,
                row[i % n],
                i as f32 / n as f32,
                0.75 * (1. - j as f32 / (rows.len() - 1) as f32),
            );
            if i > 0 && j > 0 {
                let stride = n as u32 + 1;
                quad(&mut m, [d - 1 - stride, d - stride, d, d - 1]);
            }
        }
    }
    for (k, row) in [&rows[0], rows.last().unwrap()].into_iter().enumerate() {
        let center = poles.map_or_else(|| ring_center(row), |p| p[k]);
        let u = 0.25 + k as f32 * 0.5;
        let sign = if k == 0 { -1. } else { 1. };
        let cap = vertex(&mut m, center, u, 0.875);
        for (i, &p) in row.iter().enumerate() {
            let (s, c) = (TAU * i as f32 / n as f32).sin_cos();
            vertex(&mut m, p, u + sign * c * 0.12, 0.875 - s * 0.12);
        }
        for i in 0..n {
            let a = cap + 1 + i as u32;
            let b = cap + 1 + ((i + 1) % n) as u32;
            m.indices
                .extend(if k == 0 { [cap, b, a] } else { [cap, a, b] });
        }
    }
    set_normals(&mut m)?;
    for j in 0..rows.len() {
        let a = j * (n + 1);
        let seam = unit(
            Vec3::from(m.normals[a]) + Vec3::from(m.normals[a + n]),
            "loft seam",
        )?
        .into();
        m.normals[a] = seam;
        m.normals[a + n] = seam;
    }
    if signed_volume(&m) <= 0. {
        return Err("reversed or self-crossing ring sequence".into());
    }
    Ok(m)
}

pub(super) fn frames(path: &[Vec3], up: Vec3) -> Res<Vec<[Vec3; 3]>> {
    let dirs = path
        .windows(2)
        .map(|p| unit(p[1] - p[0], "path segment"))
        .collect::<Res<Vec<_>>>()?;
    let mut z = *dirs.first().ok_or("path needs two stations")?;
    let mut x = (up - z * up.dot(z))
        .try_normalize()
        .unwrap_or_else(|| z.any_orthonormal_vector());
    let mut out = Vec::with_capacity(path.len());
    for j in 0..path.len() {
        let next = if j == 0 {
            dirs[0]
        } else if j == dirs.len() {
            dirs[j - 1]
        } else {
            unit(dirs[j - 1] + dirs[j], "path doubles back")?
        };
        if z.dot(next) < -0.999 {
            return Err("path reverses direction".into());
        }
        x = Quat::from_rotation_arc(z, next) * x;
        x = unit(x - next * x.dot(next), "transported ring")?;
        z = next;
        out.push([x, z.cross(x), z]);
    }
    Ok(out)
}

/// Precomputed arc-length polyline supporting O(log N) binary-search sampling.
pub(super) struct Polyline {
    points: Vec<Vec3>,
    cum: Vec<f32>,
    dirs: Vec<Vec3>,
}

impl Polyline {
    pub fn new(path: &[Vec3], closed: bool) -> Res<Self> {
        let len = path.len();
        let segs = if closed { len } else { len.saturating_sub(1) };
        if segs == 0 {
            return Err("empty guide".into());
        }
        let mut cum = Vec::with_capacity(segs + 1);
        let mut dirs = Vec::with_capacity(segs);
        let mut arc = 0f32;
        cum.push(0.);
        for i in 0..segs {
            let (a, b) = (path[i], path[(i + 1) % len]);
            let d = a.distance(b);
            if d <= 1e-8 || !d.is_finite() {
                return Err("repeated guide point".into());
            }
            arc += d;
            cum.push(arc);
            dirs.push((b - a) / d);
        }
        if arc <= 1e-7 || !arc.is_finite() {
            return Err("collapsed surface guide".into());
        }
        Ok(Self {
            points: path.to_vec(),
            cum,
            dirs,
        })
    }

    pub fn sample(&self, f: f32) -> (Vec3, Vec3) {
        let arc = *self.cum.last().unwrap();
        let target = arc * f.clamp(0., 1.);
        let seg = self.cum[1..]
            .partition_point(|&c| c < target)
            .min(self.dirs.len() - 1);
        let seg_len = self.cum[seg + 1] - self.cum[seg];
        let t = ((target - self.cum[seg]) / seg_len).clamp(0., 1.);
        let a = self.points[seg];
        let b = self.points[(seg + 1) % self.points.len()];
        (a.lerp(b, t), self.dirs[seg])
    }
}

pub(super) fn projected_uv(p: [Vec3; 3]) -> Res<[[f32; 2]; 3]> {
    let axis = area(p).abs().max_position();
    let uv = p.map(|p| Vec2::new(p[(axis + 1) % 3], -p[(axis + 2) % 3]));
    if (uv[1] - uv[0]).perp_dot(uv[2] - uv[0]) == 0. {
        return Err("collapsed projection chart".into());
    }
    Ok(uv.map(|v| v.to_array()))
}
