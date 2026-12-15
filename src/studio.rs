//! Studio export is non-destructive. Partition one closed solid at a time.
//! Clipping preserves exterior triangles as planar pieces. New faces seal each cut.
use crate::{Draw, Mesh, Scene, surface};
use glam::{Vec2, Vec3};
use serde_json::json;
use spade::{ConstrainedDelaunayTriangulation as Cdt, Point2, Triangulation};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
type Res<T> = Result<T, String>;
pub const LIMIT: usize = 20000;
const MAX_EXTENT_METERS: f32 = 2048. * 0.28;

#[derive(Clone, Copy)]
struct Vertex {
    p: Vec3,
    n: Vec3,
    t: Vec2,
}
impl Vertex {
    fn at(m: &Mesh, i: u32) -> Self {
        let i = i as usize;
        Self {
            p: m.positions[i].into(),
            n: m.normals[i].into(),
            t: m.uvs[i].into(),
        }
    }
    fn cut(self, other: Self, axis: usize, d: f32) -> Self {
        // Always evaluate the edge in the same order, including across a UV seam.
        let (a, b) = if self.p[axis] < other.p[axis] {
            (self, other)
        } else {
            (other, self)
        };
        let f = (d as f64 - a.p[axis] as f64) / (b.p[axis] as f64 - a.p[axis] as f64);
        let mut p = a.p.as_dvec3().lerp(b.p.as_dvec3(), f).as_vec3();
        p[axis] = d;
        Self {
            p,
            n: a.n.lerp(b.n, f as f32).normalize_or(a.n),
            t: a.t.lerp(b.t, f as f32),
        }
    }
}
fn bits(x: f32) -> u32 {
    if x == 0. { 0 } else { x.to_bits() }
}
#[derive(Default)]
struct Half {
    mesh: Mesh,
    original: HashMap<u32, u32>,
}
impl Half {
    fn push(&mut self, v: Vertex) -> u32 {
        let id = self.mesh.positions.len() as u32;
        self.mesh.positions.push(v.p.to_array());
        self.mesh.normals.push(v.n.to_array());
        self.mesh.uvs.push(v.t.to_array());
        id
    }
    fn keep(&mut self, id: u32, v: Vertex) -> u32 {
        if let Some(&i) = self.original.get(&id) {
            return i;
        }
        let i = self.push(v);
        self.original.insert(id, i);
        i
    }
}

fn cap(halves: &mut [Half; 2], segments: &[[Vec3; 2]], axis: usize) -> Res<()> {
    if segments.is_empty() {
        return Ok(());
    }
    let mut points = vec![];
    let mut map = HashMap::new();
    let edges: Vec<_> = segments
        .iter()
        .map(|seg| {
            seg.map(|p| {
                *map.entry(p.to_array().map(bits)).or_insert_with(|| {
                    points.push(p);
                    points.len() - 1
                })
            })
        })
        .collect();
    if points.len() != edges.len() || edges.iter().any(|e| e[0] == e[1]) {
        return Err("non-simple cut".into());
    }
    let project = |p: Vec3| Vec2::new(p[(axis + 1) % 3], p[(axis + 2) % 3]);
    let xy = points
        .iter()
        .map(|&p| {
            let v = project(p);
            Point2::new(v.x as f64, v.y as f64)
        })
        .collect();
    let mut conflict = false;
    let cdt = Cdt::<Point2<f64>>::try_bulk_load_cdt(xy, edges, |_| conflict = true)
        .map_err(|e| e.to_string())?;
    if conflict || cdt.num_vertices() != points.len() || cdt.num_constraints() != segments.len() {
        return Err("invalid contour".into());
    }
    // Cross each contour once to toggle interior parity. Works for holes and multiple solids.
    let mut graph = vec![vec![]; cdt.num_all_faces()];
    for edge in cdt.undirected_edges() {
        let e = edge.as_directed();
        let (a, b) = (e.face().index(), e.rev().face().index());
        graph[a].push((b, edge.is_constraint_edge()));
        graph[b].push((a, edge.is_constraint_edge()));
    }
    let mut inside = vec![None; graph.len()];
    let mut stack = vec![(cdt.outer_face().index(), false)];
    while let Some((i, parity)) = stack.pop() {
        if let Some(was) = inside[i] {
            if was != parity {
                return Err("ambiguous cut".into());
            }
            continue;
        }
        inside[i] = Some(parity);
        stack.extend(graph[i].iter().map(|&(j, toggle)| (j, parity ^ toggle)));
    }
    for (side, h) in halves.iter_mut().enumerate() {
        let n = Vec3::AXES[axis] * if side == 0 { 1. } else { -1. };
        let start = h.mesh.positions.len() as u32;
        for &p in &points {
            h.push(Vertex {
                p,
                n,
                t: project(p),
            });
        }
        for face in cdt.inner_faces() {
            if inside[face.index()] != Some(true) {
                continue;
            }
            let mut tri = face.vertices().map(|v| start + v.index() as u32);
            if side == 1 {
                tri.swap(1, 2)
            }
            h.mesh.indices.extend(tri)
        }
    }
    Ok(())
}

fn split(m: &Mesh, axis: usize, d: f32) -> Res<[Mesh; 2]> {
    let mut halves = [Half::default(), Half::default()];
    let mut segments = vec![];
    for ids in m.indices.as_chunks::<3>().0 {
        let vs = ids.map(|i| Vertex::at(m, i));
        let sides = vs.map(|v| usize::from(v.p[axis] > d));
        if sides[0] == sides[1] && sides[0] == sides[2] {
            let h = &mut halves[sides[0]];
            for k in 0..3 {
                let i = h.keep(ids[k], vs[k]);
                h.mesh.indices.push(i)
            }
            continue;
        }
        let mut poly = [[0u32; 4]; 2];
        let mut lens = [0, 0];
        let mut edge = [Vec3::ZERO; 2];
        let mut count = 0;
        for k in 0..3 {
            let j = (k + 1) % 3;
            let side = sides[k];
            poly[side][lens[side]] = halves[side].keep(ids[k], vs[k]);
            lens[side] += 1;
            if side != sides[j] {
                let v = vs[k].cut(vs[j], axis, d);
                edge[count] = v.p;
                count += 1;
                for s in 0..2 {
                    poly[s][lens[s]] = halves[s].push(v);
                    lens[s] += 1;
                }
            }
        }
        segments.push(edge);
        for s in 0..2 {
            for k in 2..lens[s] {
                halves[s]
                    .mesh
                    .indices
                    .extend([poly[s][0], poly[s][k - 1], poly[s][k]])
            }
        }
    }
    cap(&mut halves, &segments, axis)?;
    Ok(halves.map(|h| h.mesh))
}

fn partition(m: Arc<Mesh>, limit: usize, depth: usize, out: &mut Vec<Arc<Mesh>>) -> Res<()> {
    let tris = m.indices.len() / 3;
    if tris <= limit {
        out.push(m);
        return Ok(());
    }
    if depth >= 16 || out.len() >= 4096 {
        return Err("too many cuts".into());
    }
    // Prefer a wide empty interval near the median. Keep cut planes off every vertex.
    let mut candidates = vec![];
    for axis in 0..3 {
        let mut ps: Vec<_> = m.positions.iter().map(|p| p[axis]).collect();
        ps.sort_unstable_by(f32::total_cmp);
        let span = ps[ps.len() - 1] - ps[0];
        if span <= 0. {
            continue;
        }
        let mut best = vec![];
        for (i, w) in ps.windows(2).enumerate() {
            let fraction = (i + 1) as f32 / ps.len() as f32;
            if !(0.23..0.77).contains(&fraction) {
                continue;
            }
            let delta = (w[1] - w[0]) / span;
            let c = w[0] * 0.5 + w[1] * 0.5;
            if delta > 1e-6 && w[0] < c && c < w[1] {
                best.push(((fraction - 0.5).abs() * 3. - delta.sqrt(), axis, c));
            }
        }
        best.sort_by(|a, b| a.0.total_cmp(&b.0));
        candidates.extend(best.into_iter().take(3));
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, axis, d) in candidates {
        let Ok(Ok(parts)) = std::panic::catch_unwind(|| split(&m, axis, d)) else {
            continue;
        };
        if parts.iter().any(|p| {
            p.indices.is_empty()
                || p.indices.len() >= m.indices.len()
                || surface::audit(p) != [0; 3]
        }) {
            continue;
        }
        let checkpoint = out.len();
        if parts
            .into_iter()
            .all(|p| partition(Arc::new(p), limit, depth + 1, out).is_ok())
        {
            return Ok(());
        }
        out.truncate(checkpoint);
        // Avoid an exponential search when a child cannot be made small enough.
        break;
    }
    Err(format!(
        "no sealed split at {tris} triangles for limit {limit}. Try a larger limit, simplify, or separate components"
    ))
}

pub struct Prepared {
    pub draws: Vec<(String, Draw)>,
    pub sources: Vec<String>,
    pub before: usize,
    pub after: usize,
    pub limit: usize,
}
impl Prepared {
    pub fn new(scene: &Scene, limit: usize) -> Res<Self> {
        if !(128..=LIMIT).contains(&limit) {
            return Err("Studio limit must be 128..20000 triangles".into());
        }
        let originals = scene.draws();
        if originals.is_empty() {
            return Err("nothing to export".into());
        }
        let mut names: HashSet<_> = originals.iter().map(|(n, _)| n.clone()).collect();
        let mut plan = Self {
            draws: vec![],
            sources: vec![],
            before: 0,
            after: 0,
            limit,
        };
        let mut cache = HashMap::new();
        for (name, d) in originals {
            if ["_Att", "_InnerCage", "_OuterCage"]
                .iter()
                .any(|suffix| name.ends_with(suffix))
            {
                return Err(format!("{name}: reserved Studio suffix, rename object"));
            }
            plan.before += d.mesh.indices.len() / 3;
            let cached = cache.entry(Arc::as_ptr(&d.mesh));
            let parts = match cached {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    let mut parts = vec![];
                    if surface::audit(&d.mesh) != [0; 3] {
                        return Err(format!(
                            "{name}: run check, repair topology and UVs before export"
                        ));
                    }
                    partition(d.mesh.clone(), limit, 0, &mut parts)
                        .map_err(|e| format!("{name}: {e}"))?;
                    e.insert(parts)
                }
            };
            let bound = scene.rig.is_bound(&name);
            let scale = Vec3::new(
                d.matrix.x_axis.length(),
                d.matrix.y_axis.length(),
                d.matrix.z_axis.length(),
            );
            for (i, m) in parts.iter().enumerate() {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = -lo;
                let (mut local_lo, mut local_hi) = (lo, hi);
                let mut rest = bound.then(|| Vec::with_capacity(m.positions.len()));
                for &p in &m.positions {
                    let q = d.matrix.transform_point3(p.into());
                    lo = lo.min(q);
                    hi = hi.max(q);
                    if let Some(positions) = &mut rest {
                        positions.push(q.to_array());
                    } else {
                        local_lo = local_lo.min(p.into());
                        local_hi = local_hi.max(p.into());
                    }
                }
                // Only unbound nodes retain their local axes. Rotation can hide
                // an oversized local dimension in the world-aligned bounds.
                let local_size = if let Some(positions) = rest {
                    crate::rig::check_rest_faces(&m.indices, &positions)
                        .map_err(|e| format!("{name}: {e}"))?;
                    Vec3::ZERO
                } else {
                    (local_hi - local_lo) * scale
                };
                // Recovering scale from rotated axes can round up at the exact limit.
                if (hi - lo).max_element() > MAX_EXTENT_METERS
                    || local_size.max_element() > MAX_EXTENT_METERS * (1. + 4. * f32::EPSILON)
                {
                    return Err(format!(
                        "{name}: exceeds 2048 studs at meter scale, resize or divide the object"
                    ));
                }
                if (hi - lo).min_element() <= 0. {
                    return Err(format!("{name}: zero thickness"));
                }
                if m.positions.len() > 65535 {
                    return Err(format!("{name}: too many vertices"));
                }
                let id = if parts.len() == 1 {
                    name.clone()
                } else {
                    let part = format!("{name}_Part{:03}", i + 1);
                    if !names.insert(part.clone()) {
                        return Err(format!("split name collision: {part}"));
                    }
                    part
                };
                plan.after += m.indices.len() / 3;
                plan.sources.push(name.clone());
                plan.draws.push((
                    id,
                    Draw {
                        mesh: m.clone(),
                        ..d.clone()
                    },
                ));
            }
        }
        Ok(plan)
    }

    pub fn summary(&self) -> String {
        format!(
            "{} parts, {} -> {} tris incl cuts, max {}/{}",
            self.draws.len(),
            self.before,
            self.after,
            self.draws
                .iter()
                .map(|(_, d)| d.mesh.indices.len() / 3)
                .max()
                .unwrap_or(0),
            self.limit
        )
    }
    pub fn glb(&self, scene: &Scene, clip: Option<&str>) -> Res<Vec<u8>> {
        scene.rig.glb(&self.draws, &self.sources, clip)
    }
    pub fn textures(&self) -> Vec<&crate::Texture> {
        let mut seen = HashSet::new();
        self.draws
            .iter()
            .flat_map(|(_, d)| d.mat.images().into_iter().flatten())
            .filter(|t| seen.insert(Arc::as_ptr(t)))
            .map(Arc::as_ref)
            .collect()
    }
    pub(crate) fn packed(&self, t: &crate::Texture) -> Option<(f32, f32)> {
        self.draws.iter().find_map(|(_, d)| {
            d.mat
                .packed
                .as_ref()
                .filter(|p| std::ptr::eq(p.as_ref(), t))
                .map(|_| (d.mat.roughness, d.mat.metallic))
        })
    }
    pub fn manifest(&self, files: &[String]) -> Res<Vec<u8>> {
        let textures = self.textures();
        let parts:Vec<_>=self.draws.iter().zip(&self.sources).map(|((id,d),source)|{
            let file=|tex:&Arc<crate::Texture>,suffix:&str|textures.iter().position(|v|std::ptr::eq(*v,tex.as_ref())).map(|i|format!("Texture{:03}{suffix}.png",i+1));
            let texture=d.mat.texture.as_ref().and_then(|t|file(t,""));
            let normal=d.mat.normal.as_ref().and_then(|t|file(t,""));
            let rough=d.mat.packed.as_ref().and_then(|t|file(t,"R"));
            let metal=d.mat.packed.as_ref().and_then(|t|file(t,"M"));
            json!({
                "node":id, "source":source, "triangles":d.mesh.indices.len()/3, "vertices":d.mesh.positions.len(),
                "normalMap":normal,"roughnessMap":rough,"metalnessMap":metal,"baseColorLinear":d.mat.color,"texture":texture,"metallic":d.mat.metallic,"roughness":d.mat.roughness
            })
        }).collect();
        serde_json::to_vec_pretty(&json!({"generator":"JoltCAD","unit":"meter","mergeMeshes":false,"files":files,"maxTriangles":self.limit,
            "sourceTriangles":self.before,"trianglesIncludingCuts":self.after,"parts":parts})).map_err(|e|e.to_string())
    }
}
