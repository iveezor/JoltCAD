//! Turn the bundled Inter outlines into closed, fitted lettering. Keep counters
//! as holes. Bake the result into ordinary triangles for font-free delivery.
use super::*;
use ab_glyph::{Font, OutlineCurve::*};

fn contains(ring: &[Vec2], p: Vec2) -> bool {
    let mut inside = false;
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

fn encloses(outer: &[Vec2], inner: &[Vec2]) -> bool {
    let inside = inner
        .iter()
        .zip(inner.iter().cycle().skip(1))
        .filter(|&(&a, &b)| contains(outer, (a + b) * 0.5))
        .count();
    inside * 2 > inner.len()
}

pub(super) fn build(
    text: &str,
    width: f32,
    height: f32,
    depth: f32,
    steps: Option<usize>,
) -> Result<Mesh, String> {
    if text.chars().count() > 64 || text.is_empty() {
        return Err("text expects 1..64 characters, underscore for space".into());
    }
    let font = crate::media::inter_font();
    let mut pen = 0.;
    let mut previous = None;
    let mut glyphs = vec![];
    let (mut lo, mut hi) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    for c in text.replace('_', " ").chars() {
        let id = font.glyph_id(c);
        if id.0 == 0 {
            return Err(format!("missing glyph {c}"));
        }
        if let Some(last) = previous {
            pen += font.kern_unscaled(last, id);
        }
        previous = Some(id);
        if c != ' ' {
            let outline = font.outline(id).ok_or("glyph has no outline")?;
            let v = |p: ab_glyph::Point| vec2(p.x + pen, p.y);
            let mut rings = Vec::<Vec<Vec2>>::new();
            let mut path = Vec::new();
            for curve in outline.curves {
                let (a, b, c, d, n) = match curve {
                    Line(a, d) => (v(a), v(a), v(d), v(d), 1),
                    Quad(a, b, d) => (
                        v(a),
                        v(a).lerp(v(b), 2. / 3.),
                        v(d).lerp(v(b), 2. / 3.),
                        v(d),
                        steps.unwrap_or(5),
                    ),
                    Cubic(a, b, c, d) => (v(a), v(b), v(c), v(d), steps.unwrap_or(6)),
                };
                if a == d && a == b && a == c {
                    continue;
                }
                for i in 0..n {
                    let t = i as f32 / n as f32;
                    let q = a
                        .lerp(b, t)
                        .lerp(b.lerp(c, t), t)
                        .lerp(b.lerp(c, t).lerp(c.lerp(d, t), t), t);
                    lo = lo.min(q);
                    hi = hi.max(q);
                    if path.last() != Some(&q) {
                        path.push(q)
                    }
                }
                if path.first() == Some(&d) {
                    if path.len() >= 3 {
                        rings.push(std::mem::take(&mut path));
                    }
                    path.clear();
                }
            }
            if !path.is_empty() || rings.is_empty() {
                return Err(format!("unclosed glyph {c}"));
            }
            glyphs.push(rings);
        }
        pen += font.h_advance_unscaled(id);
    }
    if glyphs.is_empty() {
        return Err("empty lettering".into());
    }
    let scale = (vec2(width, height) / (hi - lo)).min_element();
    let mut m = Mesh::default();
    for rings in glyphs {
        let depths: Vec<_> = rings
            .iter()
            .enumerate()
            .map(|(i, r)| {
                rings
                    .iter()
                    .enumerate()
                    .filter(|(j, s)| i != *j && encloses(s, r))
                    .count()
            })
            .collect();
        for (i, outer) in rings.iter().enumerate() {
            if depths[i] % 2 != 0 {
                continue;
            }
            let mut contour = outer.clone();
            let mut holes = vec![];
            for (j, hole) in rings.iter().enumerate() {
                if depths[j] == depths[i] + 1 && encloses(outer, hole) {
                    holes.push(contour.len());
                    contour.extend(hole);
                }
            }
            let xy: Vec<_> = contour
                .iter()
                .flat_map(|v| v.to_array().map(f64::from))
                .collect();
            let faces =
                earcutr::earcut(&xy, &holes, 2).map_err(|_| "glyph triangulation failed")?;
            let point = |i: usize| (contour[i] - (lo + hi) * 0.5) * scale;
            let mut edges = std::collections::BTreeSet::new();
            for &[a, mut b, mut c] in faces.as_chunks::<3>().0 {
                let det = (point(b) - point(a)).perp_dot(point(c) - point(a));
                if det.abs() <= 1e-12 {
                    continue;
                }
                if det < 0. {
                    std::mem::swap(&mut b, &mut c);
                }
                for (p, q) in [(a, b), (b, c), (c, a)] {
                    if !edges.remove(&(q, p)) {
                        edges.insert((p, q));
                    }
                }
                for (sign, order) in [(1., [a, b, c]), (-1., [a, c, b])] {
                    for j in order {
                        let p = point(j);
                        let uv = vec2(sign * p.x / width, p.y / height) + 0.5;
                        let ix = vertex(&mut m, p.extend(sign * depth * 0.5), Vec3::Z * sign, uv);
                        m.indices.push(ix);
                    }
                }
            }
            for (i, j) in edges {
                let (a, b) = (point(i), point(j));
                let normal = vec3(b.y - a.y, a.x - b.x, 0.)
                    .try_normalize()
                    .ok_or("degenerate glyph outline edge")?;
                let start = m.positions.len() as u32;
                for (v, uv) in [(a, Vec2::ZERO), (b, Vec2::X), (b, Vec2::ONE), (a, Vec2::Y)] {
                    vertex(&mut m, v.extend((uv.y - 0.5) * depth), normal, uv);
                }
                quad(&mut m, start, start + 1, start + 2, start + 3);
            }
        }
    }
    if m.indices.is_empty() || crate::surface::audit(&m) != [0; 3] {
        return Err("invalid text mesh, try simpler lettering or a larger size".into());
    }
    Ok(m)
}
