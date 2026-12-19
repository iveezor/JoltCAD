//! Signed surface probes for a named pair. Traverse a balanced triangle tree
//! for points and edges so edge/face crossings count even without a buried vertex.
use super::*;

#[derive(Default, Clone, Copy)]
pub(super) struct Contact {
    pub gap: f64,
    pub depth: f64,
    pub crossing: bool,
}
#[derive(Clone, Copy)]
struct Tri([DVec3; 3]);
struct Node {
    lo: DVec3,
    hi: DVec3,
    children: Option<(Box<Node>, Box<Node>)>,
    faces: Vec<Tri>,
}
impl Node {
    fn new(mut tris: Vec<Tri>) -> Self {
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = -lo;
        for tri in &tris {
            for p in tri.0 {
                lo = lo.min(p);
                hi = hi.max(p)
            }
        }
        let children = if tris.len() > 8 {
            let axis = (hi - lo).max_position();
            let mid = tris.len() / 2;
            let centroid = |t: &Tri| t.0[0][axis] + t.0[1][axis] + t.0[2][axis];
            tris.select_nth_unstable_by(mid, |a, b| centroid(a).total_cmp(&centroid(b)));
            let second = tris.split_off(mid);
            let first = std::mem::take(&mut tris);
            Some((Box::new(Self::new(first)), Box::new(Self::new(second))))
        } else {
            None
        };
        Self {
            lo,
            hi,
            children,
            faces: tris,
        }
    }
    fn nearest(&self, p: DVec3, best: &mut f64, work: &mut usize) -> Res<()> {
        spend(work, 1)?;
        if p.distance_squared(p.clamp(self.lo, self.hi)) >= *best {
            return Ok(());
        }
        if let Some((a, b)) = &self.children {
            let (a, b) = if p.distance_squared(p.clamp(a.lo, a.hi))
                <= p.distance_squared(p.clamp(b.lo, b.hi))
            {
                (a, b)
            } else {
                (b, a)
            };
            a.nearest(p, best, work)?;
            b.nearest(p, best, work)?;
        }
        for &tri in &self.faces {
            *best = best.min(distance_squared(p, tri.0));
        }
        Ok(())
    }
    // Vertex/face probes miss the closest points of two skew edges. Only
    // interior line minima are needed here, endpoints are covered already.
    fn edge_gap(&self, a: DVec3, b: DVec3, best: &mut f64, work: &mut usize) -> Res<()> {
        spend(work, 1)?;
        let lower = (self.lo - a.max(b))
            .max(a.min(b) - self.hi)
            .max(DVec3::ZERO);
        if lower.length_squared() >= *best * *best {
            return Ok(());
        }
        if let Some((left, right)) = &self.children {
            left.edge_gap(a, b, best, work)?;
            right.edge_gap(a, b, best, work)?;
        }
        let v = b - a;
        for &Tri(points) in &self.faces {
            for i in 0..3 {
                let c = points[i];
                let w = points[(i + 1) % 3] - c;
                let normal = v.cross(w);
                let denom = normal.length_squared();
                if denom <= 1e-28 * v.length_squared() * w.length_squared() {
                    continue;
                }
                let u = (c - a).cross(w).dot(normal) / denom;
                let s = (c - a).cross(v).dot(normal) / denom;
                if (0. ..=1.).contains(&u) && (0. ..=1.).contains(&s) {
                    *best = best.min((a + v * u).distance(c + w * s));
                }
            }
        }
        Ok(())
    }
    fn hits(
        &self,
        o: DVec3,
        d: DVec3,
        cap: f64,
        times: &mut Vec<f64>,
        work: &mut usize,
    ) -> Res<()> {
        spend(work, 1)?;
        let mut lo = 0f64;
        let mut hi = cap;
        for i in 0..3 {
            if d[i].abs() < 1e-16 {
                if o[i] < self.lo[i] || o[i] > self.hi[i] {
                    return Ok(());
                }
            } else {
                let a = (self.lo[i] - o[i]) / d[i];
                let b = (self.hi[i] - o[i]) / d[i];
                lo = lo.max(a.min(b));
                hi = hi.min(a.max(b));
                if hi < lo {
                    return Ok(());
                }
            }
        }
        if let Some((a, b)) = &self.children {
            a.hits(o, d, cap, times, work)?;
            b.hits(o, d, cap, times, work)?;
        }
        for &Tri([a, b, c]) in &self.faces {
            let e = b - a;
            let f = c - a;
            let h = d.cross(f);
            let det = e.dot(h);
            if det.abs() < 1e-20 {
                continue;
            }
            let u = (o - a).dot(h) / det;
            if !(0.0..=1.).contains(&u) {
                continue;
            }
            let q = (o - a).cross(e);
            let v = d.dot(q) / det;
            if v < 0. || u + v > 1. {
                continue;
            }
            let t = f.dot(q) / det;
            if t > 1e-10 && t < cap - 1e-10 {
                times.push(t)
            }
        }
        Ok(())
    }
    fn sample(&self, p: DVec3, out: &mut Contact, work: &mut usize) -> Res<()> {
        let mut d = f64::INFINITY;
        self.nearest(p, &mut d, work)?;
        let d = d.sqrt();
        if !d.is_finite() {
            return Err("nonfinite surface distance".into());
        }
        out.gap = out.gap.min(d);
        if p.cmplt(self.lo).any() || p.cmpgt(self.hi).any() || d < 1e-10 {
            return Ok(());
        }
        let mut hits = vec![];
        self.hits(
            p,
            DVec3::new(0.983127, 0.413817, 0.659327),
            f64::INFINITY,
            &mut hits,
            work,
        )?;
        hits.sort_by(f64::total_cmp);
        hits.dedup_by(|a, b| (*a - *b).abs() < 1e-10);
        if hits.len() % 2 == 1 {
            out.depth = out.depth.max(d);
            out.gap = 0.;
        }
        Ok(())
    }
}
pub(super) fn distance_squared(p: DVec3, [a, b, c]: [DVec3; 3]) -> f64 {
    let n = (b - a).cross(c - a);
    if n.length_squared() > 1e-30
        && [(a, b), (b, c), (c, a)]
            .into_iter()
            .all(|(x, y)| n.dot((y - x).cross(p - x)) >= 0.)
    {
        return (p - a).dot(n).powi(2) / n.length_squared();
    }
    [(a, b), (b, c), (c, a)]
        .into_iter()
        .map(|(x, y)| {
            let d = y - x;
            let u = (p - x).dot(d) / d.length_squared().max(1e-30);
            p.distance_squared(x + d * u.clamp(0., 1.))
        })
        .fold(f64::INFINITY, f64::min)
}
pub(super) fn contact(
    a: (&[Vec3], &[[u32; 3]]),
    b: (&[Vec3], &[[u32; 3]]),
    work: &mut usize,
) -> Res<Contact> {
    let mut out = Contact {
        gap: f64::INFINITY,
        ..Contact::default()
    };
    let bounds = |points: &[Vec3]| {
        points.iter().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(p.as_dvec3()), hi.max(p.as_dvec3())),
        )
    };
    let ((lo_a, hi_a), (lo_b, hi_b)) = (bounds(a.0), bounds(b.0));
    let (lo, hi) = (lo_a.max(lo_b), hi_a.min(hi_b));
    let center = (lo + hi) * 0.5;
    let mut witness = f64::INFINITY;
    for (side, ((points, indices), (other, faces))) in [(a, b), (b, a)].into_iter().enumerate() {
        if faces.is_empty() || faces.len() > 250_000 {
            return Err("contact needs 1..250000 triangles per object".into());
        }
        let node = Node::new(
            faces
                .iter()
                .map(|f| Tri(f.map(|i| other[i as usize].as_dvec3())))
                .collect(),
        );
        if lo.cmplt(hi).all() {
            // A shared interior point catches coincident shells whose every
            // surface sample lies exactly on the other shell's boundary.
            let mut probe = Contact::default();
            node.sample(center, &mut probe, work)?;
            witness = witness.min(probe.depth);
        } else {
            witness = 0.;
        }
        for p in points {
            node.sample(p.as_dvec3(), &mut out, work)?
        }
        for face in indices {
            let [x, y, z] = face.map(|i| points[i as usize].as_dvec3());
            if lo.cmplt(hi).all() {
                node.sample((x + y + z) / 3., &mut out, work)?;
            }
            for i in 0..3 {
                let a = points[face[i] as usize].as_dvec3();
                let b = points[face[(i + 1) % 3] as usize].as_dvec3();
                if side == 0 && out.gap > 0. {
                    node.edge_gap(a, b, &mut out.gap, work)?;
                }
                // Also test intervals of an edge lying between intersections.
                let mut hits = vec![];
                node.hits(a, b - a, 1., &mut hits, work)?;
                if !hits.is_empty() {
                    out.gap = 0.;
                    hits.extend([0., 1.]);
                    hits.sort_by(f64::total_cmp);
                    for ts in hits.windows(2) {
                        if ts[1] - ts[0] < 1e-10 {
                            continue;
                        }
                        node.sample(a.lerp(b, (ts[0] + ts[1]) * 0.5), &mut out, work)?;
                    }
                }
            }
        }
    }
    if witness > 0. {
        out.gap = 0.;
        out.depth = out.depth.max(witness);
    }
    out.crossing = out.depth > 1e-9;
    Ok(out)
}
