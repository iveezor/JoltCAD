//! Local red/green subdivision. Edge decisions are made on welded points and
//! corners are split per UV chart, so the refinement boundary has no T-junctions.
use super::*;
use glam::Vec2;
use rayon::prelude::*;
use std::collections::HashSet;

type Edge = [Point; 2];

pub(super) struct Patch<'a> {
    pub center: Vec3,
    pub radius: f32,
    pub edge_limit: f32,
    pub detail: Option<&'a Tree<'a>>,
    pub detail_weights: Option<&'a [Skin]>,
    pub cage: f32,
    pub matrix: Mat4,
}
#[derive(Clone, Debug, Default)]
pub(super) struct Record {
    pub before: usize,
    pub after: usize,
    pub marked: usize,
    pub projected: usize,
    pub color_pixels: usize,
    pub color_misses: usize,
    pub weight_samples: usize,
    pub misses: usize,
    pub changed: usize,
    pub max_move: f32,
    pub weights: bool,
    pub last: Weak<Mesh>,
}

impl Record {
    pub fn report(&self, name: &str) -> String {
        format!(
            "{name} before={} after={} added={} marked={} transition={} projected={} misses={} max_projection_m={:.7} weights={} color={} color_pixels={} color_misses={} weight_samples={}",
            self.before,
            self.after,
            self.after - self.before,
            self.marked,
            self.changed - self.marked,
            self.projected,
            self.misses,
            self.max_move,
            self.weights,
            if self.color_pixels > 0 {
                "projected"
            } else {
                "material+uv"
            },
            self.color_pixels,
            self.color_misses,
            self.weight_samples
        )
    }
}

fn split_pattern([a, b, c]: [u32; 3], mid: [Option<u32>; 3], out: &mut Vec<u32>) {
    match mid {
        [None, None, None] => out.extend([a, b, c]),
        [Some(x), None, None] => out.extend([a, x, c, x, b, c]),
        [Some(x), Some(y), None] => out.extend([a, x, c, x, b, y, x, y, c]),
        [Some(x), Some(y), Some(z)] => out.extend([a, x, z, x, b, y, z, y, c, x, y, z]),
        _ => split_pattern([b, c, a], [mid[1], mid[2], mid[0]], out),
    }
}
pub(super) fn split(
    m: &mut Mesh,
    w: &mut Option<Weights>,
    masks: &mut Option<Vec<u32>>,
    patch: Option<&Patch<'_>>,
    stats: &mut Record,
) -> Res<bool> {
    let mut edges = HashSet::new();
    let mut marked = HashSet::new();
    if let Some(p) = patch {
        for (f, &tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            if f.is_multiple_of(4096) {
                crate::operation::checkpoint()?
            }
            let pos = points(m, tri).map(|v| p.matrix.transform_point3(v));
            if project::triangle_distance(p.center, pos) > p.radius {
                continue;
            }
            for i in 0..3 {
                let j = (i + 1) % 3;
                if pos[i].distance(pos[j]) > p.edge_limit {
                    edges.insert(edge_key(m, tri[i], tri[j]));
                    marked.insert(f);
                }
            }
        }
        if edges.is_empty() {
            return Ok(false);
        }
    }
    let has = |a, b| patch.is_none() || edges.contains(&edge_key(m, a, b));
    let mut size = m.indices.len() / 3;
    for &[a, b, c] in m.indices.as_chunks::<3>().0 {
        size += usize::from(has(a, b)) + usize::from(has(b, c)) + usize::from(has(c, a));
    }
    if size > MAX_SURFACE {
        return Err(format!(
            "refinement needs {size} triangles, limit {MAX_SURFACE}"
        ));
    }
    let mut out = Mesh {
        indices: Vec::with_capacity(size * 3),
        positions: m.positions.clone(),
        normals: m.normals.clone(),
        uvs: m.uvs.clone(),
    };
    let mut cache = HashMap::new();
    let mut projections = HashMap::<Edge, (Vec3, Option<Anchor>)>::new();
    let inverse = patch.map(|p| p.matrix.inverse());
    for (face, &tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
        if face.is_multiple_of(4096) {
            crate::operation::checkpoint()?
        }
        let mut mid = [None; 3];
        for i in 0..3 {
            let (a, b) = (tri[i], tri[(i + 1) % 3]);
            if !has(a, b) {
                continue;
            }
            let key = (a.min(b), a.max(b));
            if let Some(&v) = cache.get(&key) {
                mid[i] = Some(v);
                continue;
            }
            let (a, b) = (a as usize, b as usize);
            let mut point = (Vec3::from(m.positions[a]) + Vec3::from(m.positions[b])) * 0.5;
            let mut normal = None;
            let mut weight = w
                .as_ref()
                .map(|weights| mix_skin([(weights[a], 0.5), (weights[b], 0.5)]));
            if let Some(p) = patch
                && let Some(detail) = p.detail
            {
                let key = edge_key(m, a as u32, b as u32);
                let (position, anchor) = if let Some(&hit) = projections.get(&key) {
                    hit
                } else {
                    let q = p.matrix.transform_point3(point);
                    let hit = detail.nearest(q)?;
                    let value = if hit.distance <= p.cage {
                        stats.projected += 1;
                        stats.max_move = stats.max_move.max(hit.distance);
                        (
                            inverse.unwrap().transform_point3(hit.point),
                            Some(hit.anchor),
                        )
                    } else {
                        stats.misses += 1;
                        (point, None)
                    };
                    projections.insert(key, value);
                    value
                };
                point = position;
                if let Some(anchor) = anchor {
                    normal = Some(unit(
                        p.matrix
                            .transpose()
                            .transform_vector3(anchor.normal(detail.mesh)?),
                        "detail normal",
                    )?);
                    if let (Some(_), Some(fine)) = (weight, p.detail_weights) {
                        weight = Some(anchor.skin(fine));
                        stats.weight_samples += 1;
                    }
                }
            }
            // Defer endpoint-normal average until after detail projection, with a
            // face-normal fallback when opposite 180-degree endpoint normals cancel.
            let normal = match normal {
                Some(n) => n,
                None => unit(
                    Vec3::from(m.normals[a]) + Vec3::from(m.normals[b]),
                    "subdivision normal",
                )
                .or_else(|_| unit(area(points(m, tri)), "subdivision normal"))?,
            };
            if !valid(point) {
                return Err("subdivision point out of range".into());
            }
            let uv = (Vec2::from(m.uvs[a]) + Vec2::from(m.uvs[b])) * 0.5;
            let k = vertex(&mut out, point, uv.x, uv.y);
            out.normals[k as usize] = normal.into();
            if let Some(masks) = masks.as_mut() {
                // A new point belongs to a corrective region only if both
                // endpoints did. Preserve the original vertices verbatim.
                masks.push(masks[a] & masks[b]);
            }
            if let Some(weight) = weight {
                w.as_mut().unwrap().push(weight);
            }
            cache.insert(key, k);
            mid[i] = Some(k);
        }
        if mid.iter().any(Option::is_some) {
            stats.changed += 1;
            stats.marked += usize::from(patch.is_none() || marked.contains(&face));
        }
        let start = out.indices.len();
        split_pattern(tri, mid, &mut out.indices);
        let before = area(points(m, tri)).as_dvec3();
        for &child in out.indices[start..].as_chunks::<3>().0 {
            if before.dot(area(points(&out, child)).as_dvec3()) <= 0. {
                return Err(format!(
                    "projection folds face {face}, reduce cage or patch depth"
                ));
            }
        }
    }
    *m = out;
    Ok(true)
}

impl State {
    pub(super) fn refine(&mut self, s: &mut Scene, name: &str, args: &[&str]) -> Res<()> {
        let [center, radius, levels, rest @ ..] = args else {
            return Err("use help dynpatch".into());
        };
        let o = Options::new(
            rest,
            &["edge", "detail", "cage", "strict", "color", "weights"],
        )?;
        let levels = count(levels, 1, 5)?;
        let target = source(s, name)?;
        if self.nodes.contains_key(name) {
            return Err("orgrelease the procedural output before changing topology".into());
        }
        #[cfg(feature = "sculpt")]
        if self.sculpts.contains_key(name) {
            return Err("sculptfreeze before changing topology".into());
        }
        let detail = o.get("detail");
        if detail == Some(name) || detail.is_some() != o.get("cage").is_some() {
            return Err("detail and cage must be paired on a separate dense object".into());
        }
        let high = detail.map(|id| world_source(s, id)).transpose()?;
        let tree = high.as_ref().map(Tree::new).transpose()?;
        let color = o.get("color").map(|x| count(x, 64, 1024)).transpose()?;
        if color.is_some() && detail.is_none() {
            return Err("color reprojection needs detail and cage".into());
        }
        let fine = match o.get("weights") {
            Some("keep") => None,
            None | Some("detail") => detail.map(|id| skin(s, id)).transpose()?.flatten(),
            _ => return Err("weights needs keep or detail".into()),
        };
        let explicit_detail = o.get("weights") == Some("detail");
        if explicit_detail && fine.is_none() {
            return Err("weights=detail needs a bound detail mesh".into());
        }
        let patch = Patch {
            center: xyz(center)?,
            radius: length(radius)?,
            edge_limit: o.num("edge", 0., 0., 1e6)?,
            detail: tree.as_ref(),
            detail_weights: fine.as_deref(),
            cage: o.num("cage", 0., 1e-6, 1e6)?,
            matrix: target.draw(s).matrix,
        };
        // A sphere is convex. Without displacement, every descendant of
        // a fully contained triangle remains selected on every pass.
        if patch.detail.is_none() && patch.edge_limit == 0. {
            let growth = 4usize.pow(levels as u32) - 1;
            let mut lower_bound = target.tris();
            for &tri in target.mesh.indices.as_chunks::<3>().0 {
                if points(&target.mesh, tri).into_iter().all(|p| {
                    patch.matrix.transform_point3(p).distance(patch.center) <= patch.radius
                }) {
                    lower_bound += growth;
                    if lower_bound > MAX_SURFACE {
                        return Err(format!("refinement would exceed {MAX_SURFACE} triangles"));
                    }
                }
            }
        }
        let mut w = skin(s, name)?;
        let mut masks = s.rig.corrective_masks(name, &target.draw(s));
        let mut m = (*target.mesh).clone();
        let mut r = Record {
            before: m.indices.len() / 3,
            weights: w.is_some(),
            ..Default::default()
        };
        // Keep existing and split vertices inside the patch consistent whenever
        // both target and detail are bound and `weights` is omitted.
        let transfer =
            explicit_detail || (o.get("weights").is_none() && w.is_some() && fine.is_some());
        if transfer {
            let dense = tree.as_ref().ok_or("missing detail mesh")?;
            let values = fine.as_deref().ok_or("missing detail weights")?;
            let was_bound = w.is_some();
            let bindings = w.get_or_insert_with(|| vec![Skin::default(); m.positions.len()]);
            for (i, &p) in m.positions.iter().enumerate() {
                let point = patch.matrix.transform_point3(p.into());
                if was_bound && point.distance(patch.center) > patch.radius {
                    continue;
                }
                let hit = dense.nearest(point)?;
                if hit.distance > patch.cage {
                    if !was_bound {
                        return Err(format!(
                            "weight at vertex {i} misses the detail cage, skin the target first"
                        ));
                    }
                    r.misses += 1;
                } else {
                    bindings[i] = hit.anchor.skin(values);
                    r.weight_samples += 1;
                }
            }
            r.weights = true;
        }
        if let Some(dense) = tree.as_ref() {
            dense.reset_budget(48_000_000);
        }
        for _ in 0..levels {
            if !split(&mut m, &mut w, &mut masks, Some(&patch), &mut r)? {
                break;
            }
        }
        if r.changed == 0 {
            return Err("patch missed the surface or all edges meet the target".into());
        }
        r.after = m.indices.len() / 3;
        publish(s, name, m, w, None, masks.as_deref())?;
        if let Some(size) = color {
            let src = detail.ok_or("missing detail mesh")?;
            transfer_color(s, name, src, size as u32, &patch, &mut r)?;
        }
        if o.flag("strict", false)? && r.misses + r.color_misses > 0 {
            return Err(format!(
                "{} detail projection misses and {} color misses",
                r.misses, r.color_misses
            ));
        }
        r.last = Arc::downgrade(&s.get(name)?.mesh);
        self.patches.insert(name.to_string(), r);
        self.rebuild(s, vec![name.to_string()], false)
    }
}

// Reproject albedo only where the brush intersects the surface. Retain
// original map coordinates, material channels and outside albedo. Center
// samples on overlapping UVs are rejected by the shared atlas rasterizer.
fn transfer_color(
    s: &mut Scene,
    name: &str,
    detail: &str,
    size: u32,
    patch: &Patch<'_>,
    r: &mut Record,
) -> Res<()> {
    let tree = patch
        .detail
        .ok_or("color reprojection requires a detail surface")?;
    let high = s.get(detail)?.draw(s);
    let target = s.get(name)?.draw(s);
    let items = [(name.to_owned(), target)];
    let draw = &items[0].1;
    atlas::preflight(&items, size, 2)?;
    let mut texture = atlas::empty(size);
    let mut mask = vec![0u8; size as usize * size as usize];
    let pixels = texture.rgb.as_chunks_mut::<3>().0;
    let reflected = high.matrix.determinant() < 0.;
    let mut queries = Vec::<(usize, Vec3, Vec3, f32)>::new();
    atlas::raster(
        &items,
        None,
        size,
        &mut mask,
        |_, pixel, face, weights, _| {
            let color = atlas::albedo(draw, face, weights);
            let tri = draw.mesh.indices.as_chunks::<3>().0[face];
            let [a, b, c] = points(&draw.mesh, tri);
            let p = draw
                .matrix
                .transform_point3(a * weights.x + b * weights.y + c * weights.z);
            let radial = p.distance(patch.center) / patch.radius;
            if radial < 1. {
                queries.push((pixel, color, p, radial));
            } else {
                pixels[pixel] = atlas::srgb(color);
            }
        },
    )?;
    tree.reset_budget(48_000_000usize.max(queries.len().saturating_mul(256)));
    type ColorChunk = (Vec<(usize, [u8; 3])>, usize, usize);
    let chunks: Res<Vec<ColorChunk>> = queries
        .par_chunks(256)
        .map(|chunk| {
            crate::operation::checkpoint()?;
            let limit = tree.budget_snapshot();
            let mut spent = 0;
            let mut out = Vec::with_capacity(chunk.len());
            let mut hits = 0usize;
            let mut misses = 0usize;
            for &(pixel, mut color, p, radial) in chunk {
                let hit = tree.nearest_local(p, &mut spent, limit)?;
                if hit.distance <= patch.cage {
                    let mut bary = hit.anchor.bary;
                    if reflected {
                        std::mem::swap(&mut bary.y, &mut bary.z);
                    }
                    let source = atlas::albedo(&high, hit.face, bary);
                    color = color.lerp(source, falloff((radial - 0.8) / 0.2));
                    hits += 1;
                } else {
                    misses += 1;
                }
                out.push((pixel, atlas::srgb(color)));
            }
            tree.spend(spent)?;
            Ok((out, hits, misses))
        })
        .collect();
    for (out, hits, misses) in chunks? {
        r.color_pixels += hits;
        r.color_misses += misses;
        for (pixel, rgb) in out {
            pixels[pixel] = rgb;
        }
    }
    if r.color_pixels == 0 {
        return Err("no detail color projected, enlarge patch, cage or texture".into());
    }
    atlas::bleed(&mut texture, mask, 2);
    s.apply_atlas(&items, texture)
}
