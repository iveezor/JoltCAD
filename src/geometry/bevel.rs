//! Convex fillets. Offset the supporting planes, then sweep a sphere over
//! the resulting faces, edges and corners. Triangulation diagonals disappear.
use super::*;
use glam::{DMat3, DVec3};
use std::collections::BTreeMap;

type Sample = (Vec3, Vec3);

pub(crate) fn bevel(src: &Mesh, radius: f32, steps: usize) -> Result<Mesh, String> {
    const SHAPE: &str = "bevel needs a closed convex solid with three planes at each corner";
    const LARGE: &str = "bevel radius collapses a face, use a smaller radius";
    if !(1..=16).contains(&steps) || radius <= 0. || !radius.is_finite() {
        return Err("bevel id positive_radius [segments=3, 1..16]".into());
    }
    if src.indices.len() > 4096 * 3 || crate::surface::audit(src)[..2] != [0, 0] {
        return Err("bevel needs a closed low-poly mesh up to 4096 triangles".into());
    }
    let mut planes: Vec<(DVec3, f64)> = Vec::new();
    let mut points = BTreeMap::new();
    for &p in &src.positions {
        points
            .entry(crate::surface::key(p))
            .or_insert(Vec3::from(p).as_dvec3());
    }
    let lo = points.values().copied().fold(DVec3::INFINITY, DVec3::min);
    let span = points
        .values()
        .copied()
        .fold(DVec3::NEG_INFINITY, DVec3::max)
        - lo;
    let eps = span.max_element() * 2e-7;
    for tri in src.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| points[&crate::surface::key(src.positions[i as usize])]);
        let n = (b - a).cross(c - a).try_normalize().ok_or(SHAPE)?;
        let h = n.dot(a);
        if let Some(&(_, existing)) = planes.iter().find(|(m, _)| m.distance_squared(n) < 1e-12) {
            if (existing - h).abs() > eps {
                return Err(SHAPE.into());
            }
        } else {
            if planes.len() >= 258 {
                return Err("bevel supports at most 258 planes".into());
            }
            planes.push((n, h));
        }
    }
    let mut faces = vec![Vec::new(); planes.len()];
    let mut edges = BTreeMap::<(usize, usize), Vec<usize>>::new();
    let mut corners = Vec::new();
    let r = radius as f64;
    let mut limiting = (f64::INFINITY, DVec3::ZERO);
    for p in points.into_values() {
        let mut adjacent = Vec::new();
        for (i, (n, h)) in planes.iter().enumerate() {
            let d = h - n.dot(p);
            if d < -eps {
                return Err(SHAPE.into());
            }
            if d <= eps {
                adjacent.push(i);
            }
        }
        // Ignore vertices in the interior of a flat cap or a straight edge.
        if adjacent.len() < 3 {
            continue;
        }
        let [a, b, c] = adjacent[..] else {
            return Err(SHAPE.into());
        };
        let m = DMat3::from_cols(planes[a].0, planes[b].0, planes[c].0);
        if m.determinant().abs() < 1e-9 {
            return Err(SHAPE.into());
        }
        // A plane loses clearance where n·(p-r*d)+r=h-epsilon.
        // Evaluate all corners so the hint is feasible across the solid.
        let direction = m.transpose().inverse() * DVec3::ONE;
        for (i, (n, h)) in planes.iter().enumerate() {
            if adjacent.contains(&i) {
                continue;
            }
            let slope = 1. - n.dot(direction);
            if slope > 0. {
                let limit = (h - eps - n.dot(p)) / slope;
                if limit < limiting.0 {
                    limiting = (limit, p)
                }
            }
        }
        let center = p - direction * r;
        if !center.is_finite() {
            return Err(LARGE.into());
        }
        for i in adjacent {
            faces[i].push(corners.len());
        }
        for pair in [(a, b), (b, c), (a, c)] {
            edges.entry(pair).or_default().push(corners.len());
        }
        corners.push((center.as_vec3(), [a, b, c]));
    }
    if r >= limiting.0 {
        let (limit, p) = limiting;
        return Err(format!(
            "{LARGE} corner={},{},{} limit_m={limit} tolerance_m={eps}",
            p.x, p.y, p.z
        ));
    }
    if corners.len() < 4 || faces.iter().any(|f| f.len() < 3) {
        return Err(SHAPE.into());
    }
    let mut out = Mesh::default();
    let normal = |i: usize| planes[i].0.as_vec3();
    let point = |i: usize, n: Vec3| -> Sample {
        let n = n.normalize();
        (corners[i].0 + radius * n, n)
    };
    let mut emit = |mut tri: [Sample; 3]| {
        let [(a, x), (b, y), (c, z)] = tri;
        let mut n = (b - a).cross(c - a).normalize_or_zero();
        if n.dot(x + y + z) < 0. {
            tri.swap(1, 2);
            n = -n;
        }
        let axis = n.abs().max_position();
        let mirror_u = n[axis] < 0.;
        for (p, dir) in tri {
            let q = ((p.as_dvec3() - lo) / span).as_vec3();
            let u = q[(axis + 1) % 3];
            let uv = vec2(if mirror_u { 1. - u } else { u }, q[(axis + 2) % 3]);
            let v = vertex(&mut out, p, if steps == 1 { n } else { dir }, uv);
            out.indices.push(v);
        }
    };
    for (i, face) in faces.iter_mut().enumerate() {
        let n = normal(i);
        let center = face.iter().map(|&j| corners[j].0).sum::<Vec3>() / face.len() as f32;
        let x = n.any_orthonormal_vector();
        let y = n.cross(x);
        let mut ordered: Vec<_> = face
            .iter()
            .map(|&j| {
                let q = corners[j].0 - center;
                (q.dot(y).atan2(q.dot(x)), j)
            })
            .collect();
        ordered.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in ordered[1..].windows(2) {
            // Multiply by `steps` so `n.normalize()` matches `at(0)`/`at(steps)` bit-for-bit.
            emit([ordered[0].1, pair[0].1, pair[1].1].map(|j| point(j, n * steps as f32)));
        }
    }
    for ((a, b), ends) in edges {
        let [i, j] = ends[..] else {
            return Err(SHAPE.into());
        };
        let at = |k: usize| normal(a) * (steps - k) as f32 + normal(b) * k as f32;
        for k in 0..steps {
            let (u, v) = (at(k), at(k + 1));
            emit([point(i, u), point(j, u), point(j, v)]);
            emit([point(i, u), point(j, v), point(i, v)]);
        }
    }
    for (i, &(_, [a, b, c])) in corners.iter().enumerate() {
        let at = |j: usize, k: usize| {
            point(
                i,
                normal(a) * (steps - j - k) as f32 + normal(b) * j as f32 + normal(c) * k as f32,
            )
        };
        for j in 0..steps {
            for k in 0..steps - j {
                emit([at(j, k), at(j + 1, k), at(j, k + 1)]);
                if j + k + 1 < steps {
                    emit([at(j + 1, k), at(j + 1, k + 1), at(j, k + 1)]);
                }
            }
        }
    }
    if crate::surface::audit(&out) != [0; 3] {
        return Err("bevel created a degenerate patch, adjust radius or segments".into());
    }
    Ok(out)
}
