//! Narrow phase for articulated teeth, gums, lids and digits. Vertex distances
//! alone miss two long crossing edges or a face sliced through its interior.
use super::*;
use glam::DVec3;

fn edge_distance(a: DVec3, b: DVec3, c: DVec3, d: DVec3) -> f64 {
    let (u, v, w) = (b - a, d - c, a - c);
    let (aa, bb, cc, dd, ee) = (u.dot(u), u.dot(v), v.dot(v), u.dot(w), v.dot(w));
    let denom = aa * cc - bb * bb;
    let mut s = if denom > aa * cc * 1e-14 {
        ((bb * ee - cc * dd) / denom).clamp(0., 1.)
    } else {
        0.
    };
    let mut t = (bb * s + ee) / cc;
    if t < 0. {
        t = 0.;
        s = (-dd / aa).clamp(0., 1.)
    } else if t > 1. {
        t = 1.;
        s = ((bb - dd) / aa).clamp(0., 1.)
    }
    (w + s * u - t * v).length()
}
fn pierces(a: DVec3, b: DVec3, [p, q, r]: [DVec3; 3]) -> bool {
    let (d, u, v) = (b - a, q - p, r - p);
    let h = d.cross(v);
    let det = u.dot(h);
    if det.abs() <= u.length() * h.length() * 1e-12 {
        return false;
    }
    let s = a - p;
    let w = s.cross(u);
    let (x, y, t) = (s.dot(h) / det, d.dot(w) / det, v.dot(w) / det);
    t > 1e-8 && t < 1. - 1e-8 && x >= -1e-9 && y >= -1e-9 && x + y <= 1. + 1e-9
}

struct Gap {
    distance: f32,
    depth: f32,
    pair: [usize; 2],
    crossed: bool,
}
impl Gap {
    fn measure(a: &Mesh, b: &Mesh, work: &mut usize) -> Res<Self> {
        let mut best = Self {
            distance: f32::INFINITY,
            depth: 0.,
            pair: [0; 2],
            crossed: false,
        };
        for (side, [src, dst]) in [[a, b], [b, a]].into_iter().enumerate() {
            let tree = Tree::new(dst)?;
            let pseudo = Pseudo::new(dst)?;
            let mut seen = std::collections::HashSet::new();
            for (i, &t) in src.indices.as_chunks::<3>().0.iter().enumerate() {
                for v in t {
                    let point = src.positions[v as usize];
                    if !seen.insert(surface::key(point)) {
                        continue;
                    }
                    let p = Vec3::from(point);
                    let h = tree.nearest(p)?;
                    if h.distance < best.distance {
                        best.distance = h.distance;
                        best.pair = if side == 0 { [i, h.face] } else { [h.face, i] };
                    }
                    best.depth = best.depth.max(-pseudo.signed(dst, p, h));
                }
            }
            if side == 0 {
                continue;
            }
            for (i, &t) in src.indices.as_chunks::<3>().0.iter().enumerate() {
                let p = points(src, t);
                let d = Vec3::splat(best.distance + 1e-7);
                let lo = p[0].min(p[1]).min(p[2]) - d;
                let hi = p[0].max(p[1]).max(p[2]) + d;
                let p = p.map(|v| v.as_dvec3());
                let cross = tree.any_box(lo, hi, |j, q| {
                    if *work == 0 {
                        return true;
                    }
                    *work -= 1;
                    let q = q.map(|v| v.as_dvec3());
                    for k in 0..3 {
                        let next = (k + 1) % 3;
                        if pierces(p[k], p[next], q) || pierces(q[k], q[next], p) {
                            best.pair = [j, i];
                            return true;
                        }
                        for h in 0..3 {
                            let length = edge_distance(p[k], p[next], q[h], q[(h + 1) % 3]) as f32;
                            if length < best.distance {
                                best.distance = length;
                                best.pair = [j, i];
                            }
                        }
                    }
                    false
                })?;
                if *work == 0 {
                    return Err(
                        "contact search limit, simplify operands or reduce sample count".into(),
                    );
                }
                if cross {
                    best.crossed = true;
                    best.distance = 0.;
                    return Ok(best);
                }
            }
        }
        Ok(best)
    }
}
pub(super) fn check(s: &Scene, a: &str, b: &str, args: &[&str]) -> Res<String> {
    if a == b {
        return Err("contact needs two objects".into());
    }
    let (clip, opts) = terms(args);
    let o = Options::new(opts, &["min", "max", "strict"])?;
    let min = o.num("min", 0., 0., 1e6)?;
    let max = o.num("max", 1e6, min, 1e6)?;
    let cost = source(s, a)?.tris() + source(s, b)?.tris();
    if cost > MAX_SURFACE {
        return Err("contacts exceed surface budget".into());
    }
    for name in [a, b] {
        if surface::audit(&s.get(name)?.mesh)[0] != 0 {
            return Err("organcontact needs closed outward parts".into());
        }
    }
    let frames = retopo::frames_for(s, clip, cost * 4)?;
    let (mut nearest, mut farthest, mut depth, mut when) = (f32::INFINITY, 0f32, 0f32, 0f32);
    let mut pair = [0; 2];
    let mut collisions = 0;
    let mut work = 3_000_000;
    for pose in &frames {
        let d = retopo::sample(s, &[a, b], pose)?;
        let m = world(&d[0])?;
        let n = world(&d[1])?;
        if signed_volume(&m) <= 0. || signed_volume(&n) <= 0. {
            return Err("organcontact needs closed outward parts".into());
        }
        let gap = Gap::measure(&m, &n, &mut work)?;
        let penetrating = gap.crossed || gap.depth > 1e-6;
        collisions += usize::from(penetrating);
        let dist = if penetrating { 0. } else { gap.distance };
        if dist < nearest {
            nearest = dist;
            pair = gap.pair;
            when = pose.as_ref().map_or(0., |p| p.1);
        }
        farthest = farthest.max(dist);
        depth = depth.max(gap.depth);
    }
    let ok = nearest + 1e-7 >= min && farthest <= max + 1e-7 && collisions == 0;
    let report = format!(
        "{a} {b} samples={} min_gap_m={nearest:.8} max_gap_m={farthest:.8} penetrations={collisions} vertex_depth_m={depth:.8} time={when:.6} faces={},{} ok={ok}",
        frames.len(),
        pair[0],
        pair[1]
    );
    if o.flag("strict", false)? && !ok {
        return Err(report);
    }
    Ok(report)
}
