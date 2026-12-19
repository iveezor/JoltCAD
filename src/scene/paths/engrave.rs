//! A union of stroke-distance contours replaces a connected planar patch.
//! Both sides of a closed stroke are constrained, so the negative space
//! remains part of the original face. No floating text or coplanar overlay.
use super::*;
use rayon::prelude::*;
use std::collections::HashSet;

type Key = [u32; 3];
type Edge = (Key, Key);
type Segment = [Vec2; 2];
fn edge(a: Key, b: Key) -> Edge {
    (a.min(b), a.max(b))
}
fn crosses([a, b]: Segment, [c, d]: Segment) -> bool {
    let orient = |p: Vec2, q: Vec2, r: Vec2| (q - p).as_dvec2().perp_dot((r - p).as_dvec2());
    a.min(b).cmple(c.max(d)).all()
        && c.min(d).cmple(a.max(b)).all()
        && orient(a, b, c) * orient(a, b, d) <= 0.
        && orient(c, d, a) * orient(c, d, b) <= 0.
}
fn contains(p: Vec2, edges: &[Segment]) -> bool {
    point_in_edges(p, edges.iter().map(|&[a, b]| (a, b)))
}

struct Plane {
    x: Vec3,
    y: Vec3,
    n: Vec3,
}
impl Plane {
    fn new(n: Vec3) -> Self {
        let x = if n.x.abs() < 0.99 { Vec3::X } else { Vec3::Y };
        Self {
            x,
            y: n.cross(x),
            n,
        }
    }
    fn uv(&self, p: Vec3) -> Vec2 {
        Vec2::new(p.dot(self.x), p.dot(self.y))
    }
    fn at(&self, uv: Vec2, z: f32) -> Vec3 {
        self.x * uv.x + self.y * uv.y + self.n * z
    }
}

struct Patch {
    remove: BTreeSet<usize>,
    rim: Vec<[usize; 2]>,
    points: Vec<Vec3>,
    height: f32,
    seed: usize,
}
fn select(m: &Mesh, tags: &[u8], plane: &Plane, p: Vec2, eps: f32) -> Res<Patch> {
    let coord = |i: u32| Vec3::from(m.positions[i as usize]);
    let mut front = None;
    let mut candidates = vec![];
    for (i, tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
        let xyz = tri.map(coord);
        let [a, b, c] = xyz;
        let normal = (b - a).cross(c - a).normalize_or_zero();
        if normal.dot(plane.n) < 0.999999 || xyz.iter().any(|q| (*q - a).dot(plane.n).abs() > eps) {
            continue;
        }
        let height = plane.n.dot(a);
        candidates.push((i, height));
        let [a, b, c] = xyz.map(|p| plane.uv(p));
        if [(a, b), (b, c), (c, a)]
            .iter()
            .all(|&(a, b)| (b - a).perp_dot(p - a) >= -eps * (b - a).length())
            && front.is_none_or(|(_, z)| height > z)
        {
            front = Some((i, height));
        }
    }
    let (seed, height) =
        front.ok_or("no planar face below the first stroke; select face or flatten the land")?;
    let mut adjacency = HashMap::<Edge, Vec<usize>>::new();
    let face_edges = |i: usize| {
        let [a, b, c] =
            m.indices.as_chunks::<3>().0[i].map(|i| surface::key(m.positions[i as usize]));
        [edge(a, b), edge(b, c), edge(c, a)]
    };
    for (i, z) in candidates {
        if (height - z).abs() > eps || tags[i] != tags[seed] {
            continue;
        }
        for e in face_edges(i) {
            adjacency.entry(e).or_default().push(i);
        }
    }
    let mut remove = BTreeSet::new();
    let mut pending = vec![seed];
    let mut contour = vec![];
    while let Some(i) = pending.pop() {
        if !remove.insert(i) {
            continue;
        }
        for e in face_edges(i) {
            match adjacency[&e].as_slice() {
                [_] => contour.push(e),
                [a, b] => pending.push(if *a == i { *b } else { *a }),
                _ => return Err("ambiguous engrave patch edge".into()),
            }
        }
    }
    let mut points = vec![];
    let mut by_key = HashMap::new();
    let mut rim = vec![];
    for (a, b) in contour {
        rim.push([a, b].map(|key| {
            *by_key.entry(key).or_insert_with(|| {
                points.push(Vec3::from_array(key.map(f32::from_bits)));
                points.len() - 1
            })
        }));
    }
    if points.len() != rim.len() || points.len() < 3 {
        return Err("engraving patch is not simple".into());
    }
    Ok(Patch {
        remove,
        rim,
        points,
        height,
        seed,
    })
}

struct Contours {
    uv: Vec<Vec2>,
    levels: Vec<f32>,
    creases: Vec<[usize; 2]>,
}
type Grid = (i32, i32);
impl Contours {
    // Marching squares places one vertex at every grid crossing. Retain
    // corners and short straight spans instead of triangulating thousands
    // of almost-collinear micrometer edges against a long patch boundary.
    // Bound each fit to 16 input edges, including at saddles and joins.
    fn reduce(&self, boundary: usize, tolerance: f32, span: f32) -> Res<Self> {
        let mut adj = vec![[usize::MAX; 2]; self.uv.len()];
        for &[a, b] in &self.creases {
            for (i, j) in [(a, b), (b, a)] {
                let slot = adj[i]
                    .iter_mut()
                    .find(|v| **v == usize::MAX)
                    .ok_or("branched groove contour")?;
                *slot = j;
            }
        }
        let mut reduced = Self {
            uv: self.uv[..boundary].to_vec(),
            levels: self.levels[..boundary].to_vec(),
            creases: vec![],
        };
        let mut seen = vec![false; adj.len()];
        for start in boundary..adj.len() {
            if seen[start] {
                continue;
            }
            let mut ring = vec![];
            let (mut at, mut prev) = (start, usize::MAX);
            while !seen[at] {
                seen[at] = true;
                ring.push(at);
                let [a, b] = adj[at];
                if b == usize::MAX {
                    return Err("open groove contour".into());
                }
                (prev, at) = (at, if a == prev { b } else { a });
            }
            if at != start || ring.len() < 3 {
                return Err("invalid groove loop".into());
            }
            let n = ring.len();
            // Start at a bend. Starting an arbitrary distance from a bend
            // can leave a very short closing segment on a long straight run.
            let turn = |i: usize| {
                let p = self.uv[ring[i]];
                let a = self.uv[ring[(i + n - 1) % n]] - p;
                let b = self.uv[ring[(i + 1) % n]] - p;
                a.normalize_or_zero().dot(b.normalize_or_zero())
            };
            let corner = (0..n).max_by(|&a, &b| turn(a).total_cmp(&turn(b))).unwrap();
            ring.rotate_left(corner);
            ring.push(ring[0]);
            let mut kept = vec![];
            let mut i = 0;
            while i < n {
                kept.push(ring[i]);
                let mut j = i + 1;
                while j < n && j - i < 16 {
                    let edge = [self.uv[ring[i]], self.uv[ring[j + 1]]];
                    if edge[0] == edge[1]
                        || edge[0].distance(edge[1]) > span
                        || ring[i + 1..=j]
                            .iter()
                            .any(|&k| seg_dist_2d(self.uv[k], edge[0], edge[1]) > tolerance)
                    {
                        break;
                    }
                    j += 1;
                }
                i = j;
            }
            let chosen = if kept.len() >= 4 {
                &kept[..]
            } else {
                &ring[..n]
            };
            let base = reduced.uv.len();
            for (i, &k) in chosen.iter().enumerate() {
                reduced.uv.push(self.uv[k]);
                reduced.levels.push(self.levels[k]);
                reduced
                    .creases
                    .push([base + i, base + (i + 1) % chosen.len()]);
            }
        }
        Ok(reduced)
    }

    fn sample(&mut self, segments: &[Segment], radius: f32, u_shape: bool, q: Quality) -> Res<()> {
        // Rasterize distance only in sparse capsules around the strokes. Visit
        // each grid cell at most once per segment, then sort keys for exact determinism.
        let cells = match q.level {
            0 => 4.,
            1 => 5.,
            _ => 8.,
        };
        let step = radius / cells;
        let origin = segments[0][0] + Vec2::new(0.217, 0.413) * step;
        let point = |(x, y): Grid| origin + Vec2::new(x as f32, y as f32) * step;
        let mut grid = HashMap::<Grid, f32>::new();
        let cutoff = 1. + 2.2 / cells;
        let max_d_sq = (cutoff * radius).powi(2);
        let r_grid = cutoff * cells + 1.;
        let inv_r = radius.recip();
        let mut work = 0_usize;
        for (si, &seg) in segments.iter().enumerate() {
            if si % 16 == 0 {
                crate::operation::checkpoint()?;
            }
            let [a, b] = seg.map(|p| (p - origin) / step);
            if a.abs().max(b.abs()).max_element() > 2_000_000. {
                return Err("marks too far apart for the requested width".into());
            }
            let y_lo = (a.y.min(b.y) - r_grid).floor() as i32;
            let y_hi = (a.y.max(b.y) + r_grid).ceil() as i32;
            let dy = b.y - a.y;
            for y in y_lo..=y_hi {
                let (x_min, x_max) = if dy.abs() < 1e-6 {
                    (a.x.min(b.x), a.x.max(b.x))
                } else {
                    let t0 = (((y as f32 - r_grid) - a.y) / dy).clamp(0., 1.);
                    let t1 = (((y as f32 + r_grid) - a.y) / dy).clamp(0., 1.);
                    let x0 = a.x + (b.x - a.x) * t0;
                    let x1 = a.x + (b.x - a.x) * t1;
                    (x0.min(x1), x0.max(x1))
                };
                let x_lo = (x_min - r_grid).floor() as i32;
                let x_hi = (x_max + r_grid).ceil() as i32;
                work = work.saturating_add((x_hi - x_lo + 1).max(0) as usize);
                if work > 6_000_000 {
                    return Err(
                        "engraving sample budget exceeded, use wider or shorter strokes".into(),
                    );
                }
                for x in x_lo..=x_hi {
                    let key = (x, y);
                    let d2 = seg_dist_sq_2d(point(key), seg[0], seg[1]);
                    if d2 <= max_d_sq {
                        let d = d2.sqrt() * inv_r;
                        grid.entry(key)
                            .and_modify(|old| *old = old.min(d))
                            .or_insert(d);
                    }
                }
            }
            if grid.len() > 180_000 {
                return Err("too many engraving cells".into());
            }
        }
        let levels: &[f32] = if u_shape {
            &[1., 0.88, 0.7, 0.52, 0.24]
        } else {
            &[1., 0.52, 0.24]
        };
        let mut sorted: Vec<Grid> = grid.keys().copied().collect();
        sorted.sort_unstable();
        let mut vertices = HashMap::new();
        for (x, y) in sorted {
            let d = grid[&(x, y)];
            let keys = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)];
            let ds = [
                d,
                *grid.get(&keys[1]).unwrap_or(&10.),
                *grid.get(&keys[2]).unwrap_or(&10.),
                *grid.get(&keys[3]).unwrap_or(&10.),
            ];
            for (index, &level) in levels.iter().enumerate() {
                let mut hits = [0; 4];
                let mut n = 0;
                for i in 0..4 {
                    let j = (i + 1) % 4;
                    if (ds[i] < level) == (ds[j] < level) {
                        continue;
                    }
                    let (a, b) = (keys[i], keys[j]);
                    let k = (a.min(b), a.max(b), index);
                    let id = *vertices.entry(k).or_insert_with(|| {
                        // Keep almost-coincident cuts apart to avoid f32 slivers.
                        let t = ((level - ds[i]) / (ds[j] - ds[i])).clamp(0.006, 0.994);
                        self.uv.push(point(a).lerp(point(b), t));
                        self.levels.push(level);
                        self.uv.len() - 1
                    });
                    hits[n] = id;
                    n += 1;
                }
                if n == 2 {
                    self.creases.push([hits[0], hits[1]]);
                }
                if n == 4 {
                    // Resolve the saddle with the same centre sign for all
                    // four edges. This preserves either the join or its void.
                    if (ds.iter().sum::<f32>() * 0.25 < level) != (ds[0] < level) {
                        hits.rotate_left(1);
                    }
                    self.creases
                        .extend([[hits[0], hits[1]], [hits[2], hits[3]]]);
                }
            }
            if self.uv.len() > MAX_FACES / 2 {
                return Err("engraving exceeds triangle budget".into());
            }
        }
        if self.creases.is_empty() {
            return Err("stroke contours are empty".into());
        }
        Ok(())
    }
}

fn level_bit(lvl: f32) -> u8 {
    [1., 0.88, 0.7, 0.52, 0.24]
        .iter()
        .position(|&x| x == lvl)
        .map_or(0, |i| 1u8 << i)
}

// Track which iso-contours enclose each CDT face by walking dual edges from
// the exterior patch rim. Prevents interior same-level ears from leaking
// exterior material or forming flat roofs across groove corners.
fn face_parity(
    faces: &[[usize; 3]],
    rim: &[[usize; 2]],
    creases: &[[usize; 2]],
    levels: &[f32],
) -> Vec<u8> {
    let ordered = |[a, b]: [usize; 2]| [a.min(b), a.max(b)];
    let rim_set: HashSet<[usize; 2]> = rim.iter().copied().map(ordered).collect();
    let mut crease_mask = HashMap::with_capacity(creases.len());
    for &[a, b] in creases {
        crease_mask.insert(ordered([a, b]), level_bit(levels[a]));
    }
    let mut edge_faces: HashMap<[usize; 2], [usize; 2]> =
        HashMap::with_capacity(faces.len() * 3 / 2);
    let mut seeds = Vec::new();
    for (fi, &f) in faces.iter().enumerate() {
        for e in [[f[0], f[1]], [f[1], f[2]], [f[2], f[0]]] {
            let key = ordered(e);
            if rim_set.contains(&key) {
                seeds.push(fi);
            }
            edge_faces
                .entry(key)
                .and_modify(|pair| pair[1] = fi)
                .or_insert([fi, usize::MAX]);
        }
    }
    let mut parity = vec![u8::MAX; faces.len()];
    let mut stack = Vec::with_capacity(faces.len());
    for fi in seeds {
        if parity[fi] == u8::MAX {
            parity[fi] = 0;
            stack.push(fi);
        }
    }
    while let Some(fi) = stack.pop() {
        let state = parity[fi];
        let f = faces[fi];
        for e in [[f[0], f[1]], [f[1], f[2]], [f[2], f[0]]] {
            let key = ordered(e);
            if rim_set.contains(&key) {
                continue;
            }
            if let Some(&[a, b]) = edge_faces.get(&key) {
                let nb = if a == fi { b } else { a };
                if nb != usize::MAX && parity[nb] == u8::MAX {
                    let flip = crease_mask.get(&key).copied().unwrap_or(0);
                    parity[nb] = state ^ flip;
                    stack.push(nb);
                }
            }
        }
    }
    parity
}

struct Cut {
    radius: f32,
    depth: f32,
    wall: f32,
    margin: f32,
    rounded: bool,
    face_tags: [u8; 3],
    quality: Quality,
}
impl Cut {
    fn cut(&self, product: &mut Built, plane: Plane, segments: &[Segment]) -> Res<f32> {
        let m = &product.mesh;
        let eps = (m
            .positions
            .iter()
            .flatten()
            .map(|v| v.abs())
            .fold(0_f32, f32::max)
            * f32::EPSILON
            * 4.)
            .max(1e-9);
        if self.depth < eps * 3. || self.radius < eps * 8. {
            return Err("engraving below coordinate precision, use a local origin".into());
        }
        let patch = select(m, &product.tags, &plane, segments[0][0], eps)?;
        let mut contours = Contours {
            uv: patch.points.iter().map(|&p| plane.uv(p)).collect(),
            levels: vec![1.; patch.points.len()],
            creases: vec![],
        };
        let boundary = patch
            .rim
            .iter()
            .map(|e| e.map(|i| contours.uv[i]))
            .collect::<Vec<_>>();
        if boundary.len() * segments.len() > 4_000_000 {
            return Err("engraving boundary check limit".into());
        }
        let pad = self.radius + self.margin + eps;
        let pad_sq = pad * pad;
        let bnd_boxes: Vec<(Vec2, Vec2)> = boundary
            .iter()
            .map(|&[a, b]| (a.min(b), a.max(b)))
            .collect();
        for (i, &[p, r]) in segments.iter().enumerate() {
            let s_lo = p.min(r) - Vec2::splat(pad);
            let s_hi = p.max(r) + Vec2::splat(pad);
            if !contains(p, &boundary)
                || boundary
                    .iter()
                    .zip(&bnd_boxes)
                    .any(|(&[a, b], &(blo, bhi))| {
                        if s_hi.x < blo.x || bhi.x < s_lo.x || s_hi.y < blo.y || bhi.y < s_lo.y {
                            return false;
                        }
                        crosses([a, b], [p, r])
                            || seg_dist_sq_2d(p, a, b)
                                .min(seg_dist_sq_2d(r, a, b))
                                .min(seg_dist_sq_2d(a, p, r))
                                .min(seg_dist_sq_2d(b, p, r))
                                <= pad_sq
                    })
            {
                return Err(format!(
                    "stroke segment {i} crosses patch or leaves insufficient margin"
                ));
            }
        }
        contours.sample(segments, self.radius, self.rounded, self.quality)?;
        let tolerance = (self.radius * 0.014).min(self.quality.chord * 0.5);
        let reduced = contours.reduce(patch.points.len(), tolerance, self.radius * 1.75)?;
        let mut faces = triangulate(&reduced.uv, &patch.rim, &reduced.creases);
        // Very narrow counterforms can touch after simplification. Keep the
        // dense source for such contours and for the back-wall probes.
        let mut chosen = if faces.is_err() {
            faces = triangulate(&contours.uv, &patch.rim, &contours.creases);
            Contours {
                uv: contours.uv.clone(),
                levels: contours.levels.clone(),
                creases: contours.creases.clone(),
            }
        } else {
            reduced
        };
        let mut faces = faces?;
        let mut parity = face_parity(&faces, &patch.rim, &chosen.creases, &chosen.levels);
        // Insert interior Steiner points into any non-sliver triangle whose
        // three vertices share one non-floor iso-level while lying inside it.
        let mut steiners = Vec::new();
        for (fi, &f) in faces.iter().enumerate() {
            let lvl = chosen.levels[f[0]];
            if lvl <= 0.24 || chosen.levels[f[1]] != lvl || chosen.levels[f[2]] != lvl {
                continue;
            }
            let bit = level_bit(lvl);
            if bit == 0 || parity[fi] == u8::MAX || (parity[fi] & bit) == 0 {
                continue;
            }
            let [p0, p1, p2] = f.map(|i| chosen.uv[i]);
            let area2 = (p1 - p0).perp_dot(p2 - p0).abs();
            let max_e = p0.distance(p1).max(p1.distance(p2)).max(p2.distance(p0));
            if max_e <= 1e-12 || area2 / max_e <= self.radius * 0.04 {
                continue;
            }
            let mid = (p0 + p1 + p2) / 3.;
            let d_m = segments
                .iter()
                .map(|&[a, b]| seg_dist_sq_2d(mid, a, b))
                .fold(f32::INFINITY, f32::min)
                .sqrt()
                / self.radius;
            if d_m < lvl - 0.02 {
                steiners.push((mid, d_m.clamp(0.24, lvl - 0.01)));
            }
        }
        if !steiners.is_empty() && chosen.uv.len() + steiners.len() < MAX_FACES / 2 {
            let prev_len = chosen.uv.len();
            for &(mid, lvl) in &steiners {
                chosen.uv.push(mid);
                chosen.levels.push(lvl);
            }
            if let Ok(new_faces) = triangulate(&chosen.uv, &patch.rim, &chosen.creases) {
                faces = new_faces;
                parity = face_parity(&faces, &patch.rim, &chosen.creases, &chosen.levels);
            } else {
                chosen.uv.truncate(prev_len);
                chosen.levels.truncate(prev_len);
            }
        }
        if m.indices.len() / 3 - patch.remove.len() + faces.len() > MAX_FACES {
            return Err("runecut exceeds face budget".into());
        }
        let items = [Draw {
            mesh: Arc::new(m.clone()),
            matrix: Mat4::IDENTITY,
            mat: Material::default(),
        }];
        let tree = crate::rays::Tree::new(&items)?;
        let mut pts = patch.points;
        let mut probe_pts = Vec::with_capacity(segments.len() * 3 + contours.uv.len());
        for &[a, b] in segments {
            for u in [a, (a + b) * 0.5, b] {
                probe_pts.push(plane.at(u, patch.height));
            }
        }
        for &uv in &contours.uv[pts.len()..] {
            probe_pts.push(plane.at(uv, patch.height));
        }
        for &(uv, _) in &steiners {
            probe_pts.push(plane.at(uv, patch.height));
        }
        let n = plane.n;
        let jitters = [
            Vec3::ZERO,
            plane.x * eps,
            -plane.x * eps,
            plane.y * eps,
            -plane.y * eps,
        ];
        let check_one = |p: Vec3| -> Res<f32> {
            let hit = jitters
                .into_iter()
                .find_map(|jitter| tree.cast(&items, p - n * eps + jitter, -n, 4e6))
                .ok_or("could not verify engraving back wall")?;
            let wall = hit.distance + eps - self.depth;
            if wall <= self.wall + eps {
                return Err(format!(
                    "cut would leave {wall:.8} m behind the mark, need >{} m",
                    self.wall
                ));
            }
            Ok(wall)
        };
        let min_wall = if probe_pts.len() >= 256 && rayon::current_num_threads() > 1 {
            let budget = crate::operation::token();
            let results: Vec<Res<f32>> = probe_pts
                .par_chunks(128)
                .map(|chunk| {
                    let mut best = f32::INFINITY;
                    for &p in chunk {
                        if budget.cancelled() {
                            return Ok(best);
                        }
                        best = best.min(check_one(p)?);
                    }
                    Ok(best)
                })
                .collect();
            budget.check()?;
            let mut best = f32::INFINITY;
            for r in results {
                best = best.min(r?);
            }
            best
        } else {
            let mut best = f32::INFINITY;
            for (i, &p) in probe_pts.iter().enumerate() {
                if i % 512 == 0 {
                    crate::operation::checkpoint()?;
                }
                best = best.min(check_one(p)?);
            }
            best
        };
        let contours = &chosen;
        for i in pts.len()..contours.uv.len() {
            let d = contours.levels[i];
            let factor = if self.rounded {
                ((1. - d * d) / (1. - 0.24 * 0.24)).max(0.).sqrt().min(1.)
            } else {
                ((1. - d) / 0.76).min(1.)
            };
            let base = plane.at(contours.uv[i], patch.height);
            pts.push(base - plane.n * (factor * self.depth));
        }
        // Extend the seed face's affine UV field onto the new wall and
        // floor. Exterior faces retain their original indices and normals.
        let seed = m.indices.as_chunks::<3>().0[patch.seed];
        let [a, b, c] = seed.map(|i| plane.uv(Vec3::from(m.positions[i as usize])).as_dvec2());
        let [u, v, w] = seed.map(|i| Vec2::from(m.uvs[i as usize]).as_dvec2());
        let area = (b - a).perp_dot(c - a);
        let mapped = contours
            .uv
            .iter()
            .map(|p| {
                let h = p.as_dvec2() - a;
                (u + (v - u) * (h.perp_dot(c - a) / area) + (w - u) * ((b - a).perp_dot(h) / area))
                    .as_vec2()
            })
            .collect::<Vec<_>>();
        let mut builder = Builder::new(1.);
        let start_tag = product.tags[patch.seed];
        let mut used = [false; 3];
        for (fi, face) in faces.into_iter().enumerate() {
            let depths = face.map(|i| contours.levels[i]);
            let min = depths.into_iter().fold(1_f32, f32::min);
            let max = depths.into_iter().fold(0_f32, f32::max);
            let p = parity[fi];
            let inside_groove = p != u8::MAX && (p & 1) != 0;
            let tag = if min == 1. && !inside_groove {
                start_tag
            } else {
                let j = if max <= 0.24 || (min == max && p != u8::MAX && (p & 16) != 0) {
                    2
                } else if max <= 0.52 || (min == max && p != u8::MAX && (p & 8) != 0) {
                    1
                } else {
                    0
                };
                used[j] = true;
                self.face_tags[j]
            };
            builder.tri(face.map(|i| pts[i]), face.map(|i| mapped[i]), tag)?;
        }
        if !used.into_iter().all(|v| v) {
            return Err("groove too small to resolve, increase width".into());
        }
        let mut replacement = builder.finish(if self.rounded { 48. } else { 4. })?;
        let mut remap = HashMap::new();
        for (i, face) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            if patch.remove.contains(&i) {
                continue;
            }
            replacement.tags.push(product.tags[i]);
            for &j in face {
                let ix = *remap.entry(j).or_insert_with(|| {
                    let target = &mut replacement.mesh;
                    let ix = target.positions.len() as u32;
                    target.positions.push(m.positions[j as usize]);
                    target.normals.push(m.normals[j as usize]);
                    target.uvs.push(m.uvs[j as usize]);
                    ix
                });
                replacement.mesh.indices.push(ix);
            }
        }
        product.mesh = replacement.mesh;
        product.tags = replacement.tags;
        Ok(min_wall)
    }
}

pub(super) fn apply(
    s: &Scene,
    spec: &Spec,
    q: Quality,
    inputs: &mut Inputs,
    mut product: Built,
) -> Res<Built> {
    let mut allowed = vec![
        "face", "width", "depth", "wall", "margin", "kind", "wallmat", "enamel", "core", "copies",
        "offset",
    ];
    allowed.extend_from_slice(QUALITY_KEYS);
    spec.opts.check(&allowed)?;
    let [curves] = spec.args.as_slice() else {
        return Err("runecut id stroke[,stroke...] [key=value ...]".into());
    };
    let o = &spec.opts;
    let width = o.number("width", 0.002, 1e-6, 1e4)?;
    let depth = o.number("depth", width * 0.34, 1e-7, 1e4)?;
    let wall = o.number("wall", width * 0.15, 0., 1e4)?;
    let margin = o.number("margin", 0., 0., 1e4)?;
    let rounded = match o.value("kind", "v") {
        "v" => false,
        "u" => true,
        _ => return Err("runecut kind must be v or u".into()),
    };
    let planes = match o.value("face", "front") {
        "both" => vec![-Vec3::Y, Vec3::Y],
        "front" => vec![-Vec3::Y],
        "back" => vec![Vec3::Y],
        "top" => vec![Vec3::Z],
        "bottom" => vec![-Vec3::Z],
        "left" => vec![-Vec3::X],
        "right" => vec![Vec3::X],
        _ => return Err("expected front, back, both, top, bottom, left or right".into()),
    };
    let copies = o.count("copies", 1, 1, 128)?;
    let offset = o.vector("offset", Vec3::ZERO)?;
    if copies > 1 && offset.cross(planes[0]).length() <= 1e-7 {
        return Err("multiple rune copies need an in-plane offset".into());
    }
    let max_tag = product.tags.iter().max().copied().unwrap_or(0);
    if max_tag > 252 {
        return Err("too many material bands".into());
    }
    let tags = [max_tag + 1, max_tag + 2, max_tag + 3];
    let cut = Cut {
        radius: width * 0.5,
        depth,
        wall,
        margin,
        rounded,
        face_tags: tags,
        quality: q,
    };
    let mut strokes = vec![];
    let mut path_count = 0;
    for id in curves.split(',') {
        path_count += 1;
        if path_count > 128 {
            return Err("at most 128 engraving paths".into());
        }
        let c = inputs.curve(s, id)?;
        let mut quality = q;
        quality.chord = quality.chord.min(width * 0.05);
        let (_, rows) = adaptive_eval(c.stops.clone(), quality, |t| Ok(vec![c.at(t)]))?;
        let points = rows.into_iter().map(|row| row[0]).collect::<Vec<_>>();
        for pair in points.windows(2) {
            if strokes.len() + copies > 4096 {
                return Err("over 4096 stroke segments".into());
            }
            for i in 0..copies {
                strokes.push([pair[0] + offset * i as f32, pair[1] + offset * i as f32]);
            }
        }
    }
    let mut min_wall = f32::INFINITY;
    for &n in &planes {
        let plane = Plane::new(n);
        let segments = strokes
            .iter()
            .map(|e| e.map(|p| plane.uv(p)))
            .collect::<Vec<_>>();
        if segments.iter().any(|e| e[0].distance(e[1]) < 1e-8) {
            return Err("zero-length stroke after projection".into());
        }
        min_wall = min_wall.min(cut.cut(&mut product, plane, &segments)?);
    }
    product.describe(tags[0], "groove_wall", width * 0.24, o.get("wallmat"));
    product.describe(tags[1], "enamel", width * 0.14, o.get("enamel"));
    product.describe(tags[2], "core", width * 0.24, o.get("core"));
    product.report.push_str(&format!(
        " marks_per_face={} faces={} kind={} depth_m={depth} remaining_wall_m={min_wall:.8}",
        copies * path_count,
        planes.len(),
        o.value("kind", "v")
    ));
    Ok(product)
}
