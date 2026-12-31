//! Edge collapse for any triangle soup: open, joined from parts, or folded.
//! Points only move onto a neighbor, so texture seams, borders and hard edges
//! stay exactly where they are drawn.
use super::*;
use crate::surface::key;
use glam::{DVec3, Vec2};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Squared distance to a set of weighted planes.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);
impl Quadric {
    fn plane(n: DVec3, p: DVec3, w: f64) -> Self {
        let d = -n.dot(p);
        let (a, b, c) = (n.x, n.y, n.z);
        Self(
            [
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
            ]
            .map(|v| v * w),
        )
    }
    fn add(&mut self, o: &Self) {
        self.0.iter_mut().zip(o.0).for_each(|(a, b)| *a += b);
    }
    fn at(&self, p: DVec3) -> f64 {
        let q = &self.0;
        let (x, y, z) = (p.x, p.y, p.z);
        (q[0] * x * x + q[4] * y * y + q[7] * z * z + q[9])
            + 2. * (q[1] * x * y + q[2] * x * z + q[5] * y * z)
            + 2. * (q[3] * x + q[6] * y + q[8] * z)
    }
}
#[derive(Clone, Copy)]
struct Corner {
    p: u32,
    /// Its texture point. Corners with the same one belong together.
    uv: u32,
    n: Vec3,
}
struct Net {
    points: Vec<DVec3>,
    uvs: Vec<Vec2>,
    faces: Vec<Option<[Corner; 3]>>,
    /// Faces around each point, with some that are gone.
    round: Vec<Vec<u32>>,
    cost: Vec<Quadric>,
    stamp: Vec<u32>,
    live: usize,
}
impl Net {
    fn new(m: &Mesh) -> Self {
        let (mut spots, mut pins) = (HashMap::new(), HashMap::new());
        let (mut points, mut uvs) = (vec![], vec![]);
        let ids: Vec<(u32, u32)> = m
            .positions
            .iter()
            .zip(&m.uvs)
            .map(|(&p, &t)| {
                let k = *spots.entry(key(p)).or_insert_with(|| {
                    points.push(Vec3::from(p).as_dvec3());
                    points.len() as u32 - 1
                });
                let u = *pins.entry((k, t.map(f32::to_bits))).or_insert_with(|| {
                    uvs.push(Vec2::from(t));
                    uvs.len() as u32 - 1
                });
                (k, u)
            })
            .collect();
        let mut net = Self {
            round: vec![vec![]; points.len()],
            cost: vec![Quadric::default(); points.len()],
            stamp: vec![0; points.len()],
            points,
            uvs,
            faces: vec![],
            live: 0,
        };
        for t in m.indices.as_chunks::<3>().0 {
            let c = t.map(|i| Corner {
                p: ids[i as usize].0,
                uv: ids[i as usize].1,
                n: m.normals[i as usize].into(),
            });
            if c[0].p == c[1].p || c[1].p == c[2].p || c[2].p == c[0].p {
                continue;
            }
            for c in &c {
                net.round[c.p as usize].push(net.faces.len() as u32);
            }
            net.faces.push(Some(c));
        }
        net.live = net.faces.len();
        net.weigh();
        net
    }
    fn normal(&self, c: &[Corner; 3]) -> DVec3 {
        let [a, b, c] = c.map(|c| self.points[c.p as usize]);
        (b - a).cross(c - a)
    }
    /// Planes of the faces, and walls along every line that must hold.
    fn weigh(&mut self) {
        let mut edges = HashMap::<(u32, u32), Vec<(u32, usize)>>::new();
        for (f, c) in self.faces.iter().enumerate() {
            let c = c.as_ref().unwrap();
            let n = self.normal(c);
            let area = n.length();
            if area == 0. {
                continue;
            }
            let q = Quadric::plane(n / area, self.points[c[0].p as usize], area);
            for k in 0..3 {
                self.cost[c[k].p as usize].add(&q);
                let (a, b) = (c[k].p, c[(k + 1) % 3].p);
                edges
                    .entry((a.min(b), a.max(b)))
                    .or_default()
                    .push((f as u32, k));
            }
        }
        for ((a, b), list) in edges {
            let holds = match list[..] {
                [(f, i), (g, j)] => {
                    let (f, g) = (
                        self.faces[f as usize].unwrap(),
                        self.faces[g as usize].unwrap(),
                    );
                    let ends = |c: &[Corner; 3], k: usize| {
                        let (x, y) = (c[k], c[(k + 1) % 3]);
                        if x.p == a { [x, y] } else { [y, x] }
                    };
                    let (x, y) = (ends(&f, i), ends(&g, j));
                    let seam = x[0].uv != y[0].uv || x[1].uv != y[1].uv;
                    let (n, o) = (self.normal(&f), self.normal(&g));
                    let sharp = n.dot(o) < 0.6 * n.length() * o.length();
                    if seam || sharp { 1. } else { 0. }
                }
                [_] => 4.,
                _ => 1.,
            };
            if holds == 0. {
                continue;
            }
            let (p, q) = (self.points[a as usize], self.points[b as usize]);
            let along = q - p;
            for (f, _) in list {
                let n = self.normal(self.faces[f as usize].as_ref().unwrap());
                let Some(wall) = along.cross(n).try_normalize() else {
                    continue;
                };
                let w = Quadric::plane(wall, p, holds * along.length_squared());
                self.cost[a as usize].add(&w);
                self.cost[b as usize].add(&w);
            }
        }
    }
    fn around(&self, p: u32) -> impl Iterator<Item = (u32, &[Corner; 3])> {
        self.round[p as usize]
            .iter()
            .filter_map(|&f| self.faces[f as usize].as_ref().map(|c| (f, c)))
    }
    fn others(&self, p: u32) -> Vec<u32> {
        let mut out: Vec<u32> = self
            .around(p)
            .flat_map(|(_, c)| c.map(|c| c.p))
            .filter(|&q| q != p)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
    fn price(&self, a: u32, b: u32) -> f64 {
        let mut q = self.cost[a as usize];
        q.add(&self.cost[b as usize]);
        let (p, r) = (self.points[a as usize], self.points[b as usize]);
        // Among equals the short edges go first, which keeps faces even.
        q.at(r).max(0.) + 1e-9 * p.distance_squared(r) * p.distance_squared(r).sqrt()
    }
    /// Move `a` onto `b`. Says no when that would tear, fold or stretch.
    fn merge(&mut self, a: u32, b: u32) -> bool {
        let (na, nb) = (self.others(a), self.others(b));
        let shared: Vec<(u32, [Corner; 3])> = self
            .around(a)
            .filter(|(_, c)| c.iter().any(|c| c.p == b))
            .map(|(f, c)| (f, *c))
            .collect();
        let common = na.iter().filter(|p| nb.binary_search(p).is_ok()).count();
        if shared.is_empty() || common > shared.len() {
            return false;
        }
        // Texture points of `a` and what they become at `b`.
        let mut swap: Vec<(u32, u32)> = vec![];
        let find = |c: &[Corner; 3], p: u32| *c.iter().find(|c| c.p == p).unwrap();
        for (_, c) in &shared {
            let (x, y) = (find(c, a), find(c, b));
            match swap.iter().find(|s| s.0 == x.uv) {
                Some(s) if s.1 != y.uv => return false,
                Some(_) => (),
                None => swap.push((x.uv, y.uv)),
            }
        }
        let mut next = vec![];
        for (f, c) in self.around(a) {
            if c.iter().any(|c| c.p == b) {
                continue;
            }
            let mut new = *c;
            for k in &mut new {
                if k.p == a {
                    let Some(s) = swap.iter().find(|s| s.0 == k.uv) else {
                        return false;
                    };
                    k.p = b;
                    k.uv = s.1;
                }
            }
            let (old, now) = (self.normal(c), self.normal(&new));
            let size = now.length();
            if now.dot(old) <= 0.35 * size * old.length() {
                return false;
            }
            let longest = (0..3)
                .map(|k| {
                    let (p, q) = (new[k].p as usize, new[(k + 1) % 3].p as usize);
                    self.points[p].distance_squared(self.points[q])
                })
                .fold(0., f64::max);
            if size < 1e-3 * longest {
                return false;
            }
            let turn = |c: &[Corner; 3]| {
                let [x, y, z] = c.map(|c| self.uvs[c.uv as usize]);
                (y - x).perp_dot(z - x)
            };
            if turn(c) * turn(&new) <= 0. {
                return false;
            }
            // Keep the shading of the side of a hard edge this face is on.
            for k in &mut new {
                if k.p == b {
                    let near = shared
                        .iter()
                        .map(|(_, c)| find(c, b).n)
                        .max_by(|p, q| p.dot(k.n).total_cmp(&q.dot(k.n)));
                    if let Some(n) = near.filter(|n| n.dot(k.n) > 0.7) {
                        k.n = n;
                    }
                }
            }
            next.push((f, new));
        }
        for (f, _) in &shared {
            self.faces[*f as usize] = None;
        }
        self.live -= shared.len();
        for (f, c) in next {
            self.faces[f as usize] = Some(c);
            self.round[b as usize].push(f);
        }
        let q = self.cost[a as usize];
        self.cost[b as usize].add(&q);
        self.round[a as usize].clear();
        let faces = &self.faces;
        self.round[b as usize].retain(|&f| faces[f as usize].is_some());
        self.stamp[a as usize] = u32::MAX;
        self.stamp[b as usize] += 1;
        true
    }
    fn mesh(&self) -> Mesh {
        let mut out = Mesh::default();
        let mut names = HashMap::new();
        for c in self.faces.iter().flatten() {
            let flat = self.normal(c).as_vec3().normalize_or(Vec3::Z);
            for k in c {
                // Shading that no longer fits the face it lies on.
                let n = if k.n.dot(flat) > 0.3 { k.n } else { flat };
                let p = self.points[k.p as usize].as_vec3();
                let i = *names.entry((k.p, k.uv, key(n.into()))).or_insert_with(|| {
                    out.positions.push(p.into());
                    out.normals.push(n.into());
                    out.uvs.push(self.uvs[k.uv as usize].into());
                    out.positions.len() as u32 - 1
                });
                out.indices.push(i);
            }
        }
        out
    }
}
/// Fewer triangles, as close to `target` as the form allows. Nothing moves
/// further than about `far`.
pub(super) fn thin(m: &Mesh, target: usize, far: f32) -> Mesh {
    let mut net = Net::new(m);
    #[derive(PartialEq)]
    struct Cost(f64);
    impl Eq for Cost {}
    impl PartialOrd for Cost {
        fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(o))
        }
    }
    impl Ord for Cost {
        fn cmp(&self, o: &Self) -> std::cmp::Ordering {
            self.0.total_cmp(&o.0)
        }
    }
    let mut queue = BinaryHeap::new();
    let offer = |net: &Net, queue: &mut BinaryHeap<_>, a: u32, b: u32| {
        for (a, b) in [(a, b), (b, a)] {
            let when = (net.stamp[a as usize], net.stamp[b as usize]);
            queue.push(Reverse((Cost(net.price(a, b)), a, b, when)));
        }
    };
    for a in 0..net.points.len() as u32 {
        for b in net.others(a) {
            if a < b {
                offer(&net, &mut queue, a, b);
            }
        }
    }
    let mut steps = 0u32;
    while net.live > target {
        let Some(Reverse((Cost(cost), a, b, when))) = queue.pop() else {
            break;
        };
        if when != (net.stamp[a as usize], net.stamp[b as usize]) {
            continue;
        }
        // The cost is a squared distance times the area it was measured over.
        let area: f64 = net.around(a).map(|(_, c)| net.normal(c).length()).sum();
        if cost > f64::from(far * far) * area {
            continue;
        }
        steps += 1;
        if steps.is_multiple_of(4096) && crate::operation::checkpoint().is_err() {
            break;
        }
        if net.merge(a, b) {
            for c in net.others(b) {
                offer(&net, &mut queue, b, c);
            }
        }
    }
    net.mesh()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn grid(n: u32, bump: f32) -> Mesh {
        let mut m = Mesh::default();
        for y in 0..=n {
            for x in 0..=n {
                let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
                m.positions
                    .push([u, v, bump * (u * 7.).sin() * (v * 5.).cos()]);
                m.normals.push([0., 0., 1.]);
                m.uvs.push([u, v]);
            }
        }
        for y in 0..n {
            for x in 0..n {
                let k = y * (n + 1) + x;
                m.indices
                    .extend([k, k + 1, k + n + 2, k, k + n + 2, k + n + 1]);
            }
        }
        m
    }
    #[test]
    fn an_open_sheet_keeps_its_border_and_its_layout() {
        let flat = thin(&grid(20, 0.), 2, 1.);
        assert_eq!(flat.indices.len() / 3, 2);
        let area = |m: &Mesh| -> f32 {
            let t = m.indices.as_chunks::<3>().0;
            t.iter()
                .map(|t| {
                    let [a, b, c] = t.map(|i| Vec2::from(m.uvs[i as usize]));
                    0.5 * (b - a).perp_dot(c - a)
                })
                .sum()
        };
        assert!((area(&flat) - 1.).abs() < 1e-5);
        let hilly = thin(&grid(40, 0.1), 300, 1.);
        assert!(hilly.indices.len() / 3 <= 300 && (area(&hilly) - 1.).abs() < 1e-4);
        for (p, t) in hilly.positions.iter().zip(&hilly.uvs) {
            let z = 0.1 * (p[0] * 7.).sin() * (p[1] * 5.).cos();
            assert!((p[2] - z).abs() < 1e-6 && p[0] == t[0] && p[1] == t[1]);
        }
    }
}
