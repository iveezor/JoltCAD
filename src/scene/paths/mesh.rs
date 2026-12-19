//! Shared sewing and capping for sweeps, lofts, ornament and engraving.
//! All source distances are metres. UV differences represent physical travel
//! divided by the repeat distance, independent of the number of rings.
use super::*;
use spade::{ConstrainedDelaunayTriangulation as Cdt, Point2, Triangulation};

pub(super) const MAX_FACES: usize = 160_000;
#[derive(Clone, Debug)]
pub(super) struct Feature {
    pub name: &'static str,
    pub size: f32,
}

#[derive(Default)]
pub(super) struct Built {
    pub mesh: Mesh,
    pub tags: Vec<u8>,
    pub finishes: BTreeMap<u8, String>,
    pub features: BTreeMap<u8, Feature>,
    pub report: String,
}
impl Built {
    pub fn describe(&mut self, tag: u8, name: &'static str, size: f32, material: Option<&String>) {
        self.features.insert(tag, Feature { name, size });
        if let Some(m) = material {
            self.finishes.insert(tag, m.clone());
        }
    }
    pub fn validate(&self) -> Res<()> {
        let m = &self.mesh;
        if m.indices.is_empty()
            || m.indices.len() / 3 > MAX_FACES
            || m.positions.len() != m.uvs.len()
            || m.positions.len() != m.normals.len()
            || m.indices.len() != self.tags.len() * 3
            || m.positions
                .iter()
                .flatten()
                .any(|x| !x.is_finite() || x.abs() > 1e6)
            || m.uvs
                .iter()
                .flatten()
                .any(|x| !x.is_finite() || x.abs() > 1e8)
            || m.normals
                .iter()
                .any(|n| !(0.98..=1.02).contains(&Vec3::from(*n).length_squared()))
        {
            return Err("invalid path mesh or recipe exceeds 160000 triangles".into());
        }
        let [edges, bad, uv] = surface::audit(m);
        if edges + bad + uv != 0 {
            return Err(format!(
                "path mesh failed closure: edges={edges}, degenerate={bad}, uv0={uv}"
            ));
        }
        Ok(())
    }
}
pub(super) struct Builder {
    data: Built,
    repeat: f32,
}
impl Builder {
    pub fn new(repeat: f32) -> Self {
        Self {
            data: Built::default(),
            repeat,
        }
    }
    pub fn count(&self) -> usize {
        self.data.tags.len()
    }
    pub fn tri(&mut self, points: [Vec3; 3], uv: [Vec2; 3], tag: u8) -> Res<()> {
        if self.count() >= MAX_FACES {
            return Err("path exceeds 160000 triangles".into());
        }
        let [a, b, c] = points;
        let n = (b - a)
            .cross(c - a)
            .try_normalize()
            .ok_or("collapsed triangle; check radius, scale and station spacing")?;
        let m = &mut self.data.mesh;
        for (p, u) in points.into_iter().zip(uv) {
            m.indices.push(m.positions.len() as u32);
            m.positions.push(p.into());
            m.normals.push(n.into());
            m.uvs.push((u / self.repeat).into());
        }
        self.data.tags.push(tag);
        Ok(())
    }
    pub fn quad(&mut self, p: [Vec3; 4], uv: [Vec2; 4], tag: u8) -> Res<()> {
        let [a, b, c, d] = p;
        let norm = |x: Vec3, y: Vec3, z: Vec3| (y - x).cross(z - x).normalize_or_zero();
        let q1 = norm(a, b, d).dot(norm(b, c, d));
        let q2 = norm(a, b, c).dot(norm(a, c, d));
        if q1.max(q2) < -0.05 {
            return Err("folded band, reduce the profile or add a guide".into());
        }
        let order = if q1 >= q2 {
            [[0, 1, 3], [1, 2, 3]]
        } else {
            [[0, 1, 2], [0, 2, 3]]
        };
        for face in order {
            self.tri(face.map(|i| p[i]), face.map(|i| uv[i]), tag)?;
        }
        Ok(())
    }
    pub fn cap(&mut self, loops: &[&[Vec3]], normal: Vec3, tag: u8) -> Res<()> {
        let n = normal.try_normalize().ok_or("undefined cap normal")?;
        let x = n.any_orthonormal_vector();
        let y = n.cross(x);
        let origin = loops[0][0];
        let mut points = vec![];
        let mut border = vec![];
        for ring in loops {
            if ring.len() < 3 {
                return Err("cap needs three points per contour".into());
            }
            let j = points.len();
            for i in 0..ring.len() {
                border.push([j + i, j + (i + 1) % ring.len()]);
            }
            points.extend_from_slice(ring);
        }
        let uv = points
            .iter()
            .map(|&p| Vec2::new((p - origin).dot(x), (p - origin).dot(y)))
            .collect::<Vec<_>>();
        for face in triangulate(&uv, &border, &[])? {
            self.tri(
                face.map(|i| points[i]),
                face.map(|i| Vec2::new(uv[i].x, -uv[i].y)),
                tag,
            )?;
        }
        Ok(())
    }
    pub fn band(&mut self, lower: &Ring, upper: &Ring, tags: &[u8]) -> Res<()> {
        let (a, b) = (&lower.p, &upper.p);
        let count = a.len().max(b.len());
        if count < 3
            || (a.len() != 1 && a.len() != count)
            || (b.len() != 1 && b.len() != count)
            || (tags.len() != 1 && tags.len() != count)
            || upper.v <= lower.v
        {
            return Err("incompatible or coincident section rings".into());
        }
        for i in 0..count {
            let j = (i + 1) % count;
            let tag = tags[i % tags.len()];
            let uv = |r: &Ring, k: usize| Vec2::new(r.u[k], -r.v);
            if a.len() == 1 {
                let u = (upper.u[i] + upper.u[i + 1]) * 0.5;
                self.tri(
                    [a[0], b[j], b[i]],
                    [Vec2::new(u, -lower.v), uv(upper, i + 1), uv(upper, i)],
                    tag,
                )?;
            } else if b.len() == 1 {
                let u = (lower.u[i] + lower.u[i + 1]) * 0.5;
                self.tri(
                    [a[i], a[j], b[0]],
                    [uv(lower, i), uv(lower, i + 1), Vec2::new(u, -upper.v)],
                    tag,
                )?;
            } else {
                self.quad(
                    [a[i], a[j], b[j], b[i]],
                    [
                        uv(lower, i),
                        uv(lower, i + 1),
                        uv(upper, i + 1),
                        uv(upper, i),
                    ],
                    tag,
                )?;
            }
        }
        Ok(())
    }
    pub fn tube(&mut self, rows: &[Ring], tags: &[u8], caps: bool) -> Res<()> {
        if rows.len() < 2 {
            return Err("need two or more sections".into());
        }
        for pair in rows.windows(2) {
            self.band(&pair[0], &pair[1], tags)?;
        }
        if caps {
            for (r, sign) in [(&rows[0], -1.), (rows.last().unwrap(), 1.)] {
                if r.p.len() == 1 {
                    continue;
                }
                self.cap(
                    &[&r.p],
                    ring_normal(&r.p)? * sign,
                    if tags.len() == 1 { tags[0] } else { 0 },
                )?;
            }
        }
        Ok(())
    }
    pub fn finish(mut self, crease: f32) -> Res<Built> {
        if crease > 0. {
            self.data.mesh = surface::shade(&self.data.mesh, crease)?;
        }
        // Weld full corner records, retaining UV and normal discontinuities.
        let src = std::mem::take(&mut self.data.mesh);
        let mut m = Mesh::default();
        let mut table = HashMap::new();
        for i in src.indices {
            let j = i as usize;
            let (p, n, uv) = (src.positions[j], src.normals[j], src.uvs[j]);
            let k = (surface::key(p), surface::key(n), uv.map(f32::to_bits));
            let index = *table.entry(k).or_insert_with(|| {
                let i = m.positions.len() as u32;
                m.positions.push(p);
                m.normals.push(n);
                m.uvs.push(uv);
                i
            });
            m.indices.push(index);
        }
        self.data.mesh = m;
        Ok(self.data)
    }
}

#[derive(Clone)]
pub(super) struct Ring {
    pub p: Vec<Vec3>,
    pub u: Vec<f32>,
    pub v: f32,
}
impl Ring {
    pub fn new(p: Vec<Vec3>, v: f32) -> Self {
        let mut u = Vec::with_capacity(p.len() + 1);
        u.push(0.);
        let mut length = 0_f64;
        for i in 0..p.len() {
            length += p[i].as_dvec3().distance(p[(i + 1) % p.len()].as_dvec3());
            u.push(length as f32);
        }
        Self { p, u, v }
    }
}
pub(super) fn ring_normal(r: &[Vec3]) -> Res<Vec3> {
    let o = r[0].as_dvec3();
    let area: glam::DVec3 = (1..r.len() - 1)
        .map(|i| (r[i].as_dvec3() - o).cross(r[i + 1].as_dvec3() - o))
        .sum();
    area.try_normalize()
        .map(|x| x.as_vec3())
        .ok_or_else(|| "collapsed section plane".into())
}

fn ordered([a, b]: [usize; 2]) -> [usize; 2] {
    [a.min(b), a.max(b)]
}
/// Conserve every boundary vertex, including collinear support points from
/// unequal-count sections. Constrained interior creases do not change parity.
pub(super) fn triangulate(
    uv: &[Vec2],
    border: &[[usize; 2]],
    creases: &[[usize; 2]],
) -> Res<Vec<[usize; 3]>> {
    if uv.len() > MAX_FACES || uv.iter().any(|p| !p.is_finite()) {
        return Err("invalid cap coordinates or excessive detail".into());
    }
    let points = uv
        .iter()
        .map(|p| Point2::new(p.x as f64, p.y as f64))
        .collect();
    let boundaries = border.iter().copied().map(ordered).collect::<BTreeSet<_>>();
    let edges = border.iter().chain(creases).copied().collect::<Vec<_>>();
    let mut conflict = false;
    let cdt = Cdt::<Point2<f64>>::try_bulk_load_cdt(points, edges, |_| conflict = true)
        .map_err(|_| "cap coordinates out of range")?;
    if conflict
        || cdt.num_vertices() != uv.len()
        || cdt.num_constraints() != border.len() + creases.len()
    {
        return Err("crossing, touching or duplicate boundaries".into());
    }
    let mut adj = vec![vec![]; cdt.num_all_faces()];
    for e in cdt.undirected_edges() {
        let d = e.as_directed();
        let (a, b) = (d.face().index(), d.rev().face().index());
        let cross = e.is_constraint_edge()
            && boundaries.contains(&ordered([d.from().index(), d.to().index()]));
        adj[a].push((b, cross));
        adj[b].push((a, cross));
    }
    let mut seen = vec![None; adj.len()];
    let mut stack = vec![(cdt.outer_face().index(), false)];
    while let Some((i, inside)) = stack.pop() {
        if let Some(v) = seen[i] {
            if v != inside {
                return Err("ambiguous cap boundary".into());
            }
            continue;
        }
        seen[i] = Some(inside);
        stack.extend(adj[i].iter().map(|&(j, x)| (j, inside ^ x)));
    }
    let out = cdt
        .inner_faces()
        .filter(|f| seen[f.index()] == Some(true))
        .map(|f| f.vertices().map(|v| v.index()))
        .collect::<Vec<_>>();
    if out.is_empty() || out.len() > MAX_FACES {
        return Err("invalid cap triangulation".into());
    }
    Ok(out)
}
