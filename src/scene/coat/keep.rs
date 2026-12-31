//! Paint that stays where it was when the part below it gets a new shape.
use super::*;
use crate::rays::Tree;
use glam::Vec2;
use std::collections::HashMap;

/// Commands whose pictures belong to one layout.
const BRUSHED: [&str; 4] = ["coat_", "shader_", "etch_", "print_"];

/// A new mesh with the old one's place in its picture. Every face takes the
/// layout of the closest old face that looks the same way.
pub(in crate::scene) fn carry(s: &Scene, id: &str, new: Arc<Mesh>) -> Res<Arc<Mesh>> {
    let object = s.get(id)?;
    let painted = BRUSHED.iter().any(|b| object.mat.starts_with(b))
        && s.materials[&object.mat].textures().next().is_some();
    if !painted || object.mesh.indices.is_empty() {
        return Ok(new);
    }
    let mut draw = object.draw(s);
    draw.matrix = Mat4::IDENTITY;
    let tree = Tree::new(std::slice::from_ref(&draw))?;
    let (chart, _) = atlas::islands(&draw.mesh);
    let old = &draw.mesh;
    let corners = |f: usize| {
        old.indices.as_chunks::<3>().0[f].map(|i| {
            let i = i as usize;
            (Vec3::from(old.positions[i]), Vec2::from(old.uvs[i]))
        })
    };
    let mut span: HashMap<usize, (Vec2, Vec2)> = HashMap::new();
    for (f, c) in chart.iter().enumerate() {
        let b = span
            .entry(*c)
            .or_insert((Vec2::INFINITY, Vec2::NEG_INFINITY));
        for (_, uv) in corners(f) {
            *b = (b.0.min(uv), b.1.max(uv));
        }
    }
    let faces: Vec<[Vec2; 3]> = new
        .indices
        .par_chunks_exact(3)
        .map(|t| {
            let p = [0, 1, 2].map(|k| Vec3::from(new.positions[t[k] as usize]));
            let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Z);
            let near = |at: Vec3| tree.nearest(at, Some(n), 1e6);
            let Some(hit) =
                near((p[0] + p[1] + p[2]) / 3.).or_else(|| tree.nearest(p[0], None, 1e6))
            else {
                return [Vec2::ZERO; 3];
            };
            let own = chart[hit.face];
            let [a, b, c] = corners(hit.face);
            let (e, g) = (b.0 - a.0, c.0 - a.0);
            let (ee, eg, gg) = (e.dot(e), e.dot(g), g.dot(g));
            let det = (ee * gg - eg * eg).max(1e-20);
            let (lo, hi) = span[&own];
            p.map(|p| {
                if let Some(h) = near(p).filter(|h| chart[h.face] == own) {
                    let [a, b, c] = corners(h.face);
                    return a.1 * h.weights.x + b.1 * h.weights.y + c.1 * h.weights.z;
                }
                let d = p - a.0;
                let (x, y) = (d.dot(e), d.dot(g));
                let v = (gg * x - eg * y) / det;
                let w = (ee * y - eg * x) / det;
                (a.1 + (b.1 - a.1) * v + (c.1 - a.1) * w).clamp(lo, hi)
            })
        })
        .collect();
    let mut out = Mesh::default();
    let mut seen: HashMap<(u32, [u32; 2]), u32> = HashMap::new();
    for (t, uvs) in new.indices.as_chunks::<3>().0.iter().zip(&faces) {
        for (&i, uv) in t.iter().zip(uvs) {
            let at = i as usize;
            let next = out.positions.len() as u32;
            let k = *seen
                .entry((i, uv.to_array().map(f32::to_bits)))
                .or_insert(next);
            if k == next {
                out.positions.push(new.positions[at]);
                out.normals.push(new.normals[at]);
                out.uvs.push(uv.to_array());
            }
            out.indices.push(k);
        }
    }
    Ok(Arc::new(
        crate::optimize::spread_slivers(&out).unwrap_or(out),
    ))
}
