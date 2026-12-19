//! Local, signed *geometric* curvature. A crease contributes its dihedral
//! angle along the part of the edge covered by a disk of physical radius.
//! Summing clipped lengths avoids changing the result when an edge is split.
//! Face normals are geometric, so shading edits cannot change the mask.
use super::*;
use std::{collections::HashMap, ops::Range};

/// Limit adversarial skinny triangles before starting any pixel loops.
pub(crate) fn preflight(items: &Items, size: u32, padding: u32) -> Result<()> {
    validate(items, size, padding)?;
    let mut budget = 256_000_000u64;
    let mut faces = 0;
    for (id, d) in items {
        crate::operation::checkpoint()?;
        let m = &d.mesh;
        if !d.matrix.determinant().is_finite() || m.positions.len() > 3 * 524_288 {
            return Err(format!("{id}: invalid transform or vertex budget exceeded"));
        }
        faces += m.indices.len() / 3;
        if faces > 524_288 {
            return Err("texture pass exceeds 524288 triangles, narrow selection".into());
        }
        for (i, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            if i.is_multiple_of(4096) {
                crate::operation::checkpoint()?;
            }
            if t.iter().any(|&j| {
                !Vec3::from(m.positions[j as usize]).is_finite()
                    || !Vec3::from(m.normals[j as usize]).is_finite()
            }) {
                return Err(format!("{id}: non-finite geometry at face {i}"));
            }
            let [a, b, c] = t.map(|i| Vec2::from(m.uvs[i as usize]));
            if [a, b, c]
                .iter()
                .any(|q| !q.is_finite() || q.min_element() < 0. || q.max_element() > 1.)
            {
                return Err(format!("{id}: need 0..1 UVs, unwrap first"));
            }
            let span = ((a.max(b).max(c) - a.min(b).min(c)) * size as f32)
                .ceil()
                .as_u64vec2()
                + 2;
            budget = budget
                .checked_sub(span.x * span.y + 3 * span.max_element())
                .ok_or("UV raster work limit, unwrap or split selection")?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Edge {
    start: Vec3,
    tangent: Vec3,
    length: f32,
    facing: Vec3,
    bend: f32,
    component: usize,
}
impl Edge {
    fn end(&self) -> Vec3 {
        self.start + self.tangent * self.length
    }
}

struct Branch {
    min: Vec3,
    max: Vec3,
    range: Range<usize>,
    children: Option<[usize; 2]>,
}
pub(crate) struct Curvature {
    normals: Vec<Vec3>,
    components: Vec<usize>,
    edges: Vec<Edge>,
    nodes: Vec<Branch>,
    positions: Vec<Vec3>,
}
impl Curvature {
    pub(crate) fn new(d: &Draw) -> Result<Self> {
        let m = &d.mesh;
        if m.indices.len() / 3 > 524288 {
            return Err("curvature exceeds 524288 triangles".into());
        }
        // Exclude translations to preserve small detail far from the origin.
        let positions: Vec<_> = m
            .positions
            .iter()
            .map(|&p| d.matrix.transform_vector3(p.into()))
            .collect();
        let mut normals = Vec::with_capacity(m.indices.len() / 3);
        let mut components: Vec<_> = (0..m.indices.len() / 3).collect();
        fn root(c: &mut [usize], mut i: usize) -> usize {
            while c[i] != i {
                c[i] = c[c[i]];
                i = c[i];
            }
            i
        }
        let mut edges = Vec::new();
        let mut pending = HashMap::new();
        let orientation = d.matrix.determinant().signum();
        for (f, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            if f.is_multiple_of(2048) {
                crate::operation::checkpoint()?;
            }
            let p = t.map(|i| positions[i as usize]);
            let n = (p[1] - p[0])
                .cross(p[2] - p[0])
                .try_normalize()
                .ok_or_else(|| format!("degenerate face {f} in curvature bake"))?
                * orientation;
            normals.push(n);
            let keys = t.map(|i| crate::surface::key(m.positions[i as usize]));
            for i in 0..3 {
                let j = (i + 1) % 3;
                let forward = keys[i] < keys[j];
                let pair = if forward {
                    [keys[i], keys[j]]
                } else {
                    [keys[j], keys[i]]
                };
                match pending.entry(pair) {
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        entry.insert(Some((f, forward)));
                    }
                    std::collections::hash_map::Entry::Occupied(mut entry) => {
                        let Some((g, other_forward)) = entry.get_mut().take() else {
                            return Err(format!("non-manifold edge at face {f}"));
                        };
                        if forward == other_forward {
                            return Err(format!("inconsistent winding at faces {g},{f}"));
                        }
                        let a = root(&mut components, g);
                        let b = root(&mut components, f);
                        components[b] = a;
                        let other = normals[g];
                        let delta = p[j] - p[i];
                        let length = delta.length();
                        let tangent = delta / length;
                        let bend = (n.cross(other).dot(tangent) * orientation).atan2(n.dot(other));
                        if bend.abs() < 1e-4 {
                            continue;
                        }
                        // Convex edges have positive turning with outward winding.
                        edges.push(Edge {
                            start: p[i],
                            tangent,
                            length,
                            facing: (n + other).normalize_or(n),
                            bend: bend * std::f32::consts::FRAC_2_PI,
                            component: f,
                        });
                    }
                }
            }
        }
        drop(pending);
        for f in 0..components.len() {
            components[f] = root(&mut components, f);
        }
        for e in &mut edges {
            e.component = components[e.component];
        }
        let mut result = Self {
            normals,
            edges,
            nodes: Vec::new(),
            positions,
            components,
        };
        if !result.edges.is_empty() {
            result.split(0..result.edges.len());
        }
        Ok(result)
    }
    fn split(&mut self, range: Range<usize>) -> usize {
        let index = self.nodes.len();
        let span = &mut self.edges[range.clone()];
        let mut min = Vec3::INFINITY;
        let mut max = Vec3::NEG_INFINITY;
        for e in &*span {
            min = min.min(e.start).min(e.end());
            max = max.max(e.start).max(e.end());
        }
        self.nodes.push(Branch {
            min,
            max,
            range: range.clone(),
            children: None,
        });
        if span.len() > 6 {
            let axis = (max - min).max_position();
            let mid = span.len() / 2;
            let center = |e: &Edge| e.start[axis] + e.end()[axis];
            span.select_nth_unstable_by(mid, |a, b| center(a).total_cmp(&center(b)));
            let pivot = range.start + mid;
            self.nodes[index].children =
                Some([self.split(range.start..pivot), self.split(pivot..range.end)]);
        }
        index
    }

    /// The BVH is balanced and limited to 524,288 triangles. A small local
    /// stack keeps this hot loop allocation-free.
    pub(crate) fn sample(
        &self,
        mesh: &Mesh,
        face: usize,
        w: Vec3,
        radius: f32,
        falloff: f32,
        budget: &mut u64,
    ) -> Option<[f32; 2]> {
        if self.nodes.is_empty() {
            return Some([0.; 2]);
        }
        let [a, b, c] = mesh.indices.as_chunks::<3>().0[face].map(|i| self.positions[i as usize]);
        let q = a + (b - a) * w.y + (c - a) * w.z;
        let n = self.normals[face];
        let radius2 = radius * radius;
        let mut mask = [0f32; 2];
        let mut stack = [0; 32];
        let mut depth = 1;
        while depth > 0 {
            depth -= 1;
            let node = &self.nodes[stack[depth]];
            *budget = budget.checked_sub(1)?;
            if q.clamp(node.min, node.max).distance_squared(q) >= radius2 {
                continue;
            }
            if let Some(children) = node.children {
                stack[depth] = children[0];
                stack[depth + 1] = children[1];
                depth += 2;
                continue;
            }
            *budget = budget.checked_sub(node.range.len() as u64)?;
            for e in &self.edges[node.range.clone()] {
                if e.component != self.components[face] || n.dot(e.facing) <= 0. {
                    continue;
                }
                let v = q - e.start;
                let u = v.dot(e.tangent);
                if u < -radius || u > e.length + radius {
                    continue;
                }
                let d2 = (v - e.tangent * u).length_squared();
                if d2 >= radius2 {
                    continue;
                }
                let chord = (radius2 - d2).sqrt();
                let len = (u + chord).min(e.length) - (u - chord).max(0.);
                if len <= 0. {
                    continue;
                }
                let weight = (1. - d2.sqrt() / radius).max(0.);
                let weight = if falloff == 1. {
                    weight
                } else if falloff == 2. {
                    weight * weight
                } else {
                    weight.powf(falloff)
                };
                mask[usize::from(e.bend > 0.)] += e.bend.abs() * weight * (len / (2. * chord));
            }
        }
        Some(mask.map(|v| v.min(1.)))
    }
}

/// Signed, physically sized feature masks. Red = concave, green = convex,
/// blue = original UV coverage (before dilation). RGB are linear data.
/// The input geometry, normals, albedo and illumination are untouched.
pub fn cavity(
    items: &[(String, Draw)],
    size: u32,
    padding: u32,
    radius_mm: f32,
    falloff: f32,
) -> Result<Texture> {
    if !(0.001..=1e6).contains(&radius_mm) || !(0.1..=16.).contains(&falloff) {
        return Err("cavity requires radius_mm 0.001..1000000 and falloff 0.1..16".into());
    }
    crate::operation::stage("cavity_geometry");
    preflight(items, size, padding)?;
    let radius = radius_mm / 1000.;
    let mut out = empty(size);
    let mut mask = vec![0; size as usize * size as usize];
    let mut budget = 1_200_000_000u64;
    {
        let data = pixels(&mut out.rgb);
        let mut previous = None;
        let mut failed = None;
        raster(items, None, size, &mut mask, |k, i, f, w, _| {
            if failed.is_some() {
                return;
            }
            if previous.as_ref().is_none_or(|(id, _)| *id != k) {
                match Curvature::new(&items[k].1) {
                    Ok(tree) => {
                        previous = Some((k, tree));
                        crate::operation::stage("cavity_masks");
                    }
                    Err(why) => {
                        failed = Some(format!("{}: {why}", items[k].0));
                        return;
                    }
                }
            }
            let tree = &previous.as_ref().unwrap().1;
            if let Some([dark, light]) =
                tree.sample(&items[k].1.mesh, f, w, radius, falloff, &mut budget)
            {
                data[i] = [
                    (dark * 255.).round() as u8,
                    (light * 255.).round() as u8,
                    255,
                ];
            } else {
                failed = Some("curvature work limit, reduce radius or map size".to_owned())
            }
        })?;
        if let Some(why) = failed {
            return Err(why);
        }
    }
    crate::operation::checkpoint()?;
    if padding > 0 {
        crate::operation::stage("cavity_padding");
        bleed(&mut out, mask.clone(), padding);
        for (pixel, m) in pixels(&mut out.rgb).iter_mut().zip(mask) {
            pixel[2] = m
        }
    }
    crate::operation::checkpoint()?;
    Ok(out)
}
