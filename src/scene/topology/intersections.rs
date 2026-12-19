//! Bounded broad phase and triangle separating axes in double precision.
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
        let coplanar = self.n.cross(other.n).length_squared() < 1e-20;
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
        if coplanar {
            if aa.into_iter().chain(bb).any(|e| separated(e.cross(self.n))) {
                return None;
            }
        } else if aa
            .into_iter()
            .any(|u| bb.into_iter().any(|v| separated(u.cross(v))))
        {
            return None;
        }
        Some(coplanar)
    }
}
pub(super) fn intersections(out: &Output, limit: usize) -> Res<Vec<(usize, usize, bool)>> {
    let m = &out.mesh;
    let mut tris = Vec::with_capacity(out.faces.len());
    for (i, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
        let p = t.map(|i| Vec3::from(m.positions[i as usize]).as_dvec3());
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
        tris.push(Tri {
            p,
            lo: p[0].min(p[1]).min(p[2]),
            hi: p[0].max(p[1]).max(p[2]),
            n,
            face: out.faces[i],
        });
    }
    let span = tris
        .iter()
        .map(|t| t.hi)
        .fold(DVec3::NEG_INFINITY, DVec3::max)
        - tris.iter().map(|t| t.lo).fold(DVec3::INFINITY, DVec3::min);
    let axis = span.max_position();
    tris.sort_by(|a, b| a.lo[axis].total_cmp(&b.lo[axis]));
    let mut work = 0;
    let mut hits = Vec::new();
    for (i, a) in tris.iter().enumerate() {
        for b in &tris[i + 1..] {
            if b.lo[axis] > a.hi[axis] {
                break;
            }
            work += 1;
            if work > 16_000_000 {
                return Err("intersection candidate budget exceeded, split this cage".into());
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
