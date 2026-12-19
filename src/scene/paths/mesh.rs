//! Shared sewing and capping for sweeps, lofts, ornament and engraving.
//! All source distances are metres. UV differences represent physical travel
//! divided by the repeat distance, independent of the number of rings.
use super::*;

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
        let score = |u: [Vec3; 3], v: [Vec3; 3]| match (
            (u[1] - u[0]).cross(u[2] - u[0]).try_normalize(),
            (v[1] - v[0]).cross(v[2] - v[0]).try_normalize(),
        ) {
            (Some(n1), Some(n2)) => n1.dot(n2),
            _ => -2.,
        };
        let q1 = score([a, b, d], [b, c, d]);
        let q2 = score([a, b, c], [a, c, d]);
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
            let k = (
                surface::key(p),
                surface::key(n),
                uv.map(crate::parse::f32_key),
            );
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

/// Conserve every boundary vertex, including collinear support points from
/// unequal-count sections. Constrained interior creases do not change parity.
pub(super) fn triangulate(
    uv: &[Vec2],
    border: &[[usize; 2]],
    creases: &[[usize; 2]],
) -> Res<Vec<[usize; 3]>> {
    crate::surface::cdt_triangulate(uv, border, creases, MAX_FACES)
}

pub(super) fn seg_dist_sq_2d(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let d = b - a;
    let len2 = d.length_squared();
    if len2 == 0. {
        return p.distance_squared(a);
    }
    let t = ((p - a).dot(d) / len2).clamp(0., 1.);
    p.distance_squared(a + d * t)
}
pub(super) fn seg_dist_2d(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    seg_dist_sq_2d(p, a, b).sqrt()
}
pub(super) fn seg_dist_sq_3d(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let d = b - a;
    let len2 = d.length_squared();
    if len2 == 0. {
        return p.distance_squared(a);
    }
    let t = ((p - a).dot(d) / len2).clamp(0., 1.);
    p.distance_squared(a + d * t)
}
pub(super) fn point_in_edges(p: Vec2, edges: impl Iterator<Item = (Vec2, Vec2)>) -> bool {
    let mut inside = false;
    for (a, b) in edges {
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            inside = !inside;
        }
    }
    inside
}
pub(super) fn circle_points(n: usize, r: f32, phase: f32) -> impl Iterator<Item = Vec2> {
    let step = std::f32::consts::TAU / n as f32;
    (0..n).map(move |i| Vec2::from_angle(step * (i as f32 + phase)) * r)
}

struct BvhNode {
    min: Vec3,
    max: Vec3,
    range: std::ops::Range<usize>,
    children: Option<(usize, usize)>,
}
/// Median-split AABB BVH shared by detail baking and surface margin queries.
pub(super) struct Bvh {
    items: Vec<usize>,
    nodes: Vec<BvhNode>,
}
impl Bvh {
    pub fn build(count: usize, bounds: impl Fn(usize) -> (Vec3, Vec3)) -> Self {
        let mut items: Vec<usize> = (0..count).collect();
        let mut nodes = Vec::new();
        if count > 0 {
            let b: Vec<(Vec3, Vec3)> = (0..count).map(bounds).collect();
            Self::split(&b, &mut items, &mut nodes, 0..count);
        }
        Self { items, nodes }
    }
    fn split(
        bounds: &[(Vec3, Vec3)],
        items: &mut [usize],
        nodes: &mut Vec<BvhNode>,
        range: std::ops::Range<usize>,
    ) -> usize {
        let idx = nodes.len();
        let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &i in &items[range.clone()] {
            min = min.min(bounds[i].0);
            max = max.max(bounds[i].1);
        }
        nodes.push(BvhNode {
            min,
            max,
            range: range.clone(),
            children: None,
        });
        if range.len() > 8 {
            let axis = (max - min).max_position();
            let mid = range.len() / 2;
            items[range.clone()].select_nth_unstable_by(mid, |&a, &b| {
                (bounds[a].0[axis] + bounds[a].1[axis])
                    .total_cmp(&(bounds[b].0[axis] + bounds[b].1[axis]))
            });
            let pivot = range.start + mid;
            let (l, r) = (
                Self::split(bounds, items, nodes, range.start..pivot),
                Self::split(bounds, items, nodes, pivot..range.end),
            );
            nodes[idx].children = Some((l, r));
        }
        idx
    }
    pub fn visit_near(
        &self,
        p: Vec3,
        mut limit_sq: f32,
        mut visit_leaf: impl FnMut(&[usize], &mut f32) -> bool,
    ) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = Vec::with_capacity(32);
        let d0 = p.distance_squared(p.clamp(self.nodes[0].min, self.nodes[0].max));
        if d0 <= limit_sq {
            stack.push((d0, 0usize));
        }
        while let Some((d, id)) = stack.pop() {
            if d > limit_sq {
                continue;
            }
            let node = &self.nodes[id];
            if let Some((l, r)) = node.children {
                let dl = p.distance_squared(p.clamp(self.nodes[l].min, self.nodes[l].max));
                let dr = p.distance_squared(p.clamp(self.nodes[r].min, self.nodes[r].max));
                let (near, far) = if dl <= dr {
                    ((dl, l), (dr, r))
                } else {
                    ((dr, r), (dl, l))
                };
                if far.0 <= limit_sq {
                    stack.push(far);
                }
                if near.0 <= limit_sq {
                    stack.push(near);
                }
            } else if !visit_leaf(&self.items[node.range.clone()], &mut limit_sq) {
                break;
            }
        }
    }
}
