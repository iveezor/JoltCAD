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
        let tree_a = Tree::new(a)?;
        let pseudo_a = Pseudo::new(a)?;
        let tree_b = Tree::new(b)?;
        let pseudo_b = Pseudo::new(b)?;
        for (side, src, dst, tree, pseudo) in [
            (0usize, a, b, &tree_b, &pseudo_b),
            (1usize, b, a, &tree_a, &pseudo_a),
        ] {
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
        }
        let mut best_d2 = f64::from(best.distance) * f64::from(best.distance);
        let crossed = tree_a.dual_search(&tree_b, &mut best_d2, work, |ta, tb, limit_d2| {
            let a_lo = ta.p[0].min(ta.p[1]).min(ta.p[2]);
            let a_hi = ta.p[0].max(ta.p[1]).max(ta.p[2]);
            let b_lo = tb.p[0].min(tb.p[1]).min(tb.p[2]);
            let b_hi = tb.p[0].max(tb.p[1]).max(tb.p[2]);
            let tri_d2 = f64::from(
                (a_lo - b_hi)
                    .max(b_lo - a_hi)
                    .max(Vec3::ZERO)
                    .length_squared(),
            );
            if tri_d2 > *limit_d2 * (1. + 1e-5) + 1e-14 {
                return false;
            }
            let p = ta.p.map(Vec3::as_dvec3);
            let q = tb.p.map(Vec3::as_dvec3);
            if tri_d2 <= 1e-13 {
                for k in 0..3 {
                    let next = (k + 1) % 3;
                    if pierces(p[k], p[next], q) || pierces(q[k], q[next], p) {
                        best.pair = [ta.face, tb.face];
                        return true;
                    }
                }
            }
            for k in 0..3 {
                let next = (k + 1) % 3;
                for h in 0..3 {
                    let length = edge_distance(p[k], p[next], q[h], q[(h + 1) % 3]);
                    if (length as f32) < best.distance {
                        best.distance = length as f32;
                        *limit_d2 = length * length;
                        best.pair = [ta.face, tb.face];
                    }
                }
            }
            false
        })?;
        if crossed {
            best.crossed = true;
            best.distance = 0.;
            return Ok(best);
        }
        // Coincident or coplanar-boundary solids can have zero vertex depth and no
        // strict edge piercing; probe interior witnesses inside the shared AABB.
        if best.depth <= 1e-6 && best.distance <= 1e-6 {
            let (lo_a, hi_a) = tree_a.root_bounds();
            let (lo_b, hi_b) = tree_b.root_bounds();
            let ov_lo = lo_a.max(lo_b);
            let ov_hi = hi_a.min(hi_b);
            if (ov_hi - ov_lo).min_element() > 1e-7 {
                let mid = (ov_lo + ov_hi) * 0.5;
                let ha = tree_a.nearest(mid)?;
                if pseudo_a.signed(a, mid, ha) < -1e-8 {
                    let hb = tree_b.nearest(mid)?;
                    if pseudo_b.signed(b, mid, hb) < -1e-8 {
                        best.crossed = true;
                        best.distance = 0.;
                        best.pair = [ha.face, hb.face];
                        return Ok(best);
                    }
                }
                let slack = Vec3::splat(1e-6);
                let box_lo = ov_lo - slack;
                let box_hi = ov_hi + slack;
                for (side, src, dst, t_src, p_src, t_dst, p_dst) in [
                    (0usize, a, b, &tree_a, &pseudo_a, &tree_b, &pseudo_b),
                    (1usize, b, a, &tree_b, &pseudo_b, &tree_a, &pseudo_a),
                ] {
                    for (face, &t) in src.indices.as_chunks::<3>().0.iter().enumerate() {
                        let p3 = points(src, t);
                        let f_lo = p3[0].min(p3[1]).min(p3[2]);
                        let f_hi = p3[0].max(p3[1]).max(p3[2]);
                        if f_hi.cmplt(box_lo).any() || f_lo.cmpgt(box_hi).any() {
                            continue;
                        }
                        if *work == 0 {
                            return Err(
                                "contact search limit, simplify operands or reduce sample count"
                                    .into(),
                            );
                        }
                        *work -= 1;
                        let c = (p3[0] + p3[1] + p3[2]) / 3.;
                        let hc = t_dst.nearest(c)?;
                        if p_dst.signed(dst, c, hc) < -1e-6 {
                            best.crossed = true;
                            best.distance = 0.;
                            best.pair = if side == 0 {
                                [face, hc.face]
                            } else {
                                [hc.face, face]
                            };
                            return Ok(best);
                        }
                        if let Ok(n) = unit(area(p3), "contact face") {
                            let min_edge = p3[0]
                                .distance(p3[1])
                                .min(p3[1].distance(p3[2]))
                                .min(p3[2].distance(p3[0]));
                            let eps0 = (min_edge * 1e-3).clamp(1e-7, 1e-4);
                            for eps in [eps0, eps0 * 0.01] {
                                let w = c - n * eps;
                                if p_src.signed(src, w, t_src.nearest(w)?) < -1e-8 {
                                    let hd = t_dst.nearest(w)?;
                                    if p_dst.signed(dst, w, hd) < -1e-8 {
                                        best.crossed = true;
                                        best.distance = 0.;
                                        best.pair = if side == 0 {
                                            [face, hd.face]
                                        } else {
                                            [hd.face, face]
                                        };
                                        return Ok(best);
                                    }
                                    break;
                                }
                            }
                        }
                    }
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
