//! Bounded BVH broad phase and triangle separating axes in double precision.
//! Shrink shared features by a few ulps so ordinary contact is allowed,
//! while overlaps extending beyond their common edge are still detected.
use super::*;
use glam::DVec3;

#[derive(Clone, Copy)]
struct Tri {
    p: [DVec3; 3],
    lo: DVec3,
    hi: DVec3,
    n: DVec3,
    face: usize,
}
impl Tri {
    fn overlap(&self, other: &Self) -> Option<bool> {
        let coplanar = self.n.cross(other.n).length_squared() < 1e-10;
        let (mut a, mut b) = (self.p, other.p);
        let common = a.iter().filter(|p| b.contains(p)).count();
        if common >= 2 && !coplanar {
            return None;
        }
        if common != 0 {
            for tri in [&mut a, &mut b] {
                let center = (tri[0] + tri[1] + tri[2]) / 3.;
                for pt in tri {
                    *pt = pt.lerp(center, 1e-8);
                }
            }
        }
        let separated = |axis: DVec3| {
            if axis.length_squared() < 1e-60 {
                return false;
            }
            let aa = a.map(|p| (p - a[0]).dot(axis));
            let bb = b.map(|p| (p - a[0]).dot(axis));
            let min = |q: [f64; 3]| q[0].min(q[1]).min(q[2]);
            let max = |q: [f64; 3]| q[0].max(q[1]).max(q[2]);
            max(aa) < min(bb) || max(bb) < min(aa)
        };
        if separated(self.n) || separated(other.n) {
            return None;
        }
        let axes = |p: [DVec3; 3]| [p[1] - p[0], p[2] - p[1], p[0] - p[2]];
        let (aa, bb) = (axes(a), axes(b));
        // Always test in-plane edge normals so tilted near-coplanar faces
        // with f32 normal rounding still separate cleanly in-plane.
        if aa.into_iter().any(|e| separated(e.cross(self.n)))
            || bb.into_iter().any(|e| separated(e.cross(other.n)))
        {
            return None;
        }
        if !coplanar
            && aa
                .into_iter()
                .any(|u| bb.into_iter().any(|v| separated(u.cross(v))))
        {
            return None;
        }
        Some(coplanar)
    }
}

struct Node {
    lo: DVec3,
    hi: DVec3,
    start: usize,
    end: usize,
    right: usize, // 0 means leaf; otherwise left = self + 1
}

fn build_bvh(tris: &mut [Tri], start: usize, end: usize, nodes: &mut Vec<Node>) -> usize {
    let mut lo = DVec3::INFINITY;
    let mut hi = DVec3::NEG_INFINITY;
    let mut clo = DVec3::INFINITY;
    let mut chi = DVec3::NEG_INFINITY;
    for t in &tris[start..end] {
        lo = lo.min(t.lo);
        hi = hi.max(t.hi);
        let c = (t.lo + t.hi) * 0.5;
        clo = clo.min(c);
        chi = chi.max(c);
    }
    let idx = nodes.len();
    nodes.push(Node {
        lo,
        hi,
        start,
        end,
        right: 0,
    });
    if end - start <= 8 {
        return idx;
    }
    let axis = (chi - clo).max_position();
    let mid = (start + end) / 2;
    tris[start..end].select_nth_unstable_by(mid - start, |a, b| {
        (a.lo[axis] + a.hi[axis]).total_cmp(&(b.lo[axis] + b.hi[axis]))
    });
    build_bvh(tris, start, mid, nodes);
    let right = build_bvh(tris, mid, end, nodes);
    nodes[idx].right = right;
    idx
}

pub(super) fn intersections(out: &Output, limit: usize) -> Res<Vec<(usize, usize, bool)>> {
    let m = &out.mesh;
    if out.faces.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let mut tris = Vec::with_capacity(out.faces.len());
    for (i, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
        let p = t.map(|i| Vec3::from(m.positions[i as usize]).as_dvec3());
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        tris.push(Tri {
            p,
            lo: p[0].min(p[1]).min(p[2]),
            hi: p[0].max(p[1]).max(p[2]),
            n,
            face: out.faces[i],
        });
    }
    let n = tris.len();
    let mut nodes = Vec::with_capacity(n / 2 + 1);
    build_bvh(&mut tris, 0, n, &mut nodes);
    let mut work = 0usize;
    let mut hits = Vec::new();
    let mut stack = Vec::with_capacity(64);
    for (i, a) in tris.iter().enumerate() {
        stack.clear();
        stack.push(0usize);
        while let Some(ni) = stack.pop() {
            let node = &nodes[ni];
            if node.end <= i + 1 || a.lo.cmpgt(node.hi).any() || node.lo.cmpgt(a.hi).any() {
                continue;
            }
            if node.right == 0 {
                for b in &tris[node.start.max(i + 1)..node.end] {
                    work += 1;
                    if work > 16_000_000 {
                        return Err(
                            "intersection candidate budget exceeded, split this cage".into()
                        );
                    }
                    if work.trailing_zeros() >= 12 {
                        crate::operation::checkpoint()?;
                    }
                    if a.face == b.face || a.lo.cmpgt(b.hi).any() || b.lo.cmpgt(a.hi).any() {
                        continue;
                    }
                    if let Some(coplanar) = a.overlap(b) {
                        hits.push((a.face, b.face, coplanar));
                        if hits.len() == limit {
                            return Ok(hits);
                        }
                    }
                }
            } else {
                stack.push(node.right);
                stack.push(ni + 1);
            }
        }
    }
    Ok(hits)
}
pub(super) fn reject_overlap(out: &Output) -> Res<()> {
    if let Some(&(a, b, flat)) = intersections(out, 1)?.first() {
        return Err(format!(
            "{} f{a} and f{b}",
            if flat {
                "coplanar overlap"
            } else {
                "self-intersection"
            }
        ));
    }
    Ok(())
}
