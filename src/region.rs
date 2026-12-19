//! Temporary geometric adjacency for a named loop. Render corners remain split.
use crate::{Mesh, scene::vec3, surface::key};
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

type Point = [u32; 3];
type Res<T> = Result<T, String>;
const EPS: f32 = 1e-6;

#[derive(Clone, Debug)]
pub(crate) struct Region {
    pub object: String,
    pub corners: Arc<[usize]>,
    pub(crate) points: usize,
    pub(crate) faces: usize,
}

impl Region {
    pub fn summary(&self, m: &Mesh) -> String {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for &i in self.corners.iter() {
            let p = Vec3::from(m.positions[i]);
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let [x, y, z] = m.positions[self.corners[0]];
        format!(
            "{} points={} vertices={} faces={} local_min={:?} local_max={:?} seed={x},{y},{z}",
            self.object,
            self.points,
            self.corners.len(),
            self.faces,
            lo.to_array(),
            hi.to_array()
        )
    }

    pub fn select(m: &Mesh, object: &str, axis: &str, level: &str, seed: &[&str]) -> Res<Self> {
        let mut loops = loops(m, object, axis, level)?;
        if let [s] = seed {
            let p = vec3(&s.split(',').collect::<Vec<_>>())?;
            loops.retain(|r| {
                r.corners
                    .iter()
                    .any(|&i| Vec3::from(m.positions[i]).distance(p) <= EPS)
            });
        }
        if loops.len() != 1 {
            return Err(format!(
                "{} matching loops on {object}, inspect loops {object} {axis} {level} and supply one seed",
                loops.len()
            ));
        }
        Ok(loops.pop().unwrap())
    }

    pub fn offset(&self, m: &Mesh, delta: Vec3) -> Res<Mesh> {
        let mut out = m.clone();
        let mut moved = vec![false; m.positions.len()];
        let mut destinations = HashSet::new();
        for &i in self.corners.iter() {
            moved[i] = true;
            let p = Vec3::from(m.positions[i]) + delta;
            if !p.is_finite() || p.abs().max_element() > 1e6 || p.to_array() == m.positions[i] {
                return Err("offset out of range or too small for this mesh".into());
            }
            out.positions[i] = p.into();
            destinations.insert(key(p.into()));
        }
        if destinations.len() != self.points
            || m.positions
                .iter()
                .enumerate()
                .any(|(i, &p)| !moved[i] && destinations.contains(&key(p)))
        {
            return Err("offset would merge distinct vertices".into());
        }

        // Recompute only incident shading groups. Equal original position + normal
        // joins a UV seam, but preserves distinct normals on a hard edge.
        let group = |i: usize| (key(m.positions[i]), key(m.normals[i]));
        let mut groups = HashMap::new();
        let faces = m.indices.as_chunks::<3>().0;
        for (f, face) in faces.iter().enumerate() {
            let ids = face.map(|i| i as usize);
            if !ids.iter().any(|&i| moved[i]) {
                continue;
            }
            let area = |mesh: &Mesh| {
                let [a, b, c] = ids.map(|i| Vec3::from(mesh.positions[i]).as_dvec3());
                (b - a).cross(c - a)
            };
            let (before, after) = (area(m), area(&out));
            if before.dot(after) <= 0. || after.as_vec3().length_squared() == 0. {
                return Err(format!("offset would collapse or flip triangle {f}"));
            }
            if before.normalize().dot(after.normalize()) < 1. - 1e-14 {
                for i in ids {
                    groups.insert(group(i), Vec3::ZERO);
                }
            }
        }
        if !groups.is_empty() {
            for face in faces {
                let ids = face.map(|i| i as usize);
                let p = ids.map(|i| Vec3::from(out.positions[i]));
                for j in 0..3 {
                    if let Some(sum) = groups.get_mut(&group(ids[j])) {
                        let a = p[(j + 1) % 3] - p[j];
                        let b = p[(j + 2) % 3] - p[j];
                        let normal = a.cross(b);
                        *sum += normal.try_normalize().ok_or("collapsed normal")?
                            * normal.length().atan2(a.dot(b));
                    }
                }
            }
            for (i, n) in out.normals.iter_mut().enumerate() {
                if let Some(sum) = groups.get(&group(i)) {
                    *n = sum
                        .try_normalize()
                        .ok_or("ambiguous normal after offset")?
                        .into();
                }
            }
        }
        Ok(out)
    }
}

pub(crate) fn loops(m: &Mesh, object: &str, axis: &str, level: &str) -> Res<Vec<Region>> {
    let axis = match axis {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        _ => return Err("expected local x, y or z".into()),
    };
    let values = m.positions.iter().map(|p| p[axis]);
    let z = match level {
        "min" => values.fold(f32::INFINITY, f32::min),
        "max" => values.fold(f32::NEG_INFINITY, f32::max),
        s => s
            .parse::<f32>()
            .ok()
            .filter(|v| v.abs() <= 1e6)
            .ok_or("expected min, max or local coordinate")?,
    };
    let mut edges = BTreeMap::<Point, BTreeSet<Point>>::new();
    for face in m.indices.as_chunks::<3>().0 {
        let p = face.map(|i| m.positions[i as usize]);
        // Ignore cap triangulation. A side triangle contributes the edge
        // opposite its single off-plane corner. A middle ring contributes twice.
        let on = p.map(|v| (v[axis] - z).abs() <= EPS);
        if on.iter().filter(|&&v| v).count() != 2 {
            continue;
        }
        let k = on.iter().position(|v| !*v).unwrap();
        let (a, b) = (key(p[(k + 1) % 3]), key(p[(k + 2) % 3]));
        edges.entry(a).or_default().insert(b);
        edges.entry(b).or_default().insert(a);
    }
    if edges.is_empty() {
        return Err(format!("no existing edge loop at {z} on {object}"));
    }
    let mut owner = HashMap::new();
    let mut regions = Vec::new();
    while let Some(&start) = edges.keys().next() {
        let mut stack = vec![start];
        let mut count = 0;
        while let Some(p) = stack.pop() {
            if let Some(neighbors) = edges.remove(&p) {
                if neighbors.len() != 2 {
                    return Err(format!(
                        "open or branching boundary on {object} at {:?}",
                        p.map(f32::from_bits)
                    ));
                }
                owner.insert(p, regions.len());
                count += 1;
                stack.extend(neighbors);
            }
        }
        regions.push(Region {
            object: object.into(),
            points: count,
            faces: 0,
            corners: Arc::default(),
        });
    }
    let mut corners = vec![vec![]; regions.len()];
    for (i, &p) in m.positions.iter().enumerate() {
        if let Some(&id) = owner.get(&key(p)) {
            corners[id].push(i)
        }
    }
    for (r, c) in regions.iter_mut().zip(corners) {
        r.corners = c.into()
    }
    for face in m.indices.as_chunks::<3>().0 {
        let ids = face.map(|i| owner.get(&key(m.positions[i as usize])));
        for (j, id) in ids.iter().enumerate() {
            if let &Some(&r) = id
                && !ids[..j].contains(id)
            {
                regions[r].faces += 1
            }
        }
    }
    Ok(regions)
}
