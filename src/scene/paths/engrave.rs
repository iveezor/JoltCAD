//! A union of stroke-distance contours replaces a connected planar patch.
//! Both sides of a closed stroke are constrained, so the negative space
//! remains part of the original face. No floating text or coplanar overlay.
use super::*;

type Key = [u32; 3];
type Edge = (Key, Key);
type Segment = [Vec2; 2];
fn edge(a: Key, b: Key) -> Edge {
    (a.min(b), a.max(b))
}
fn dist(p: Vec2, [a, b]: Segment) -> f32 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared()).clamp(0., 1.);
    p.distance(a + d * t)
}
fn crosses([a, b]: Segment, [c, d]: Segment) -> bool {
    let orient = |p: Vec2, q: Vec2, r: Vec2| (q - p).as_dvec2().perp_dot((r - p).as_dvec2());
    a.min(b).cmple(c.max(d)).all()
        && c.min(d).cmple(a.max(b)).all()
        && orient(a, b, c) * orient(a, b, d) <= 0.
        && orient(c, d, a) * orient(c, d, b) <= 0.
}
fn contains(p: Vec2, edges: &[Segment]) -> bool {
    edges
        .iter()
        .filter(|&&[a, b]| {
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y)
        })
        .count()
        % 2
        == 1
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
                            .any(|&k| dist(self.uv[k], edge) > tolerance)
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
        // Rasterize distance only in sparse bands around the strokes. The
        // cost limit is based on visited cells, not the blank bounding box.
        let cells = match q.level {
            0 => 4.,
            1 => 5.,
            _ => 8.,
        };
        let step = radius / cells;
        let origin = segments[0][0] + Vec2::new(0.217, 0.413) * step;
        let point = |(x, y): Grid| origin + Vec2::new(x as f32, y as f32) * step;
        let mut grid = BTreeMap::<Grid, f32>::new();
        let band = cells as i32 + 3;
        let mut work = 0_usize;
        for &seg in segments {
            let [a, b] = seg.map(|p| (p - origin) / step);
            if a.abs().max(b.abs()).max_element() > 2_000_000. {
                return Err("marks too far apart for the requested width".into());
            }
            let n = (b - a).abs().max_element().ceil() as usize;
            work = work.saturating_add((n + 1) * (band * 2 + 1).pow(2) as usize);
            if work > 6_000_000 {
                return Err(
                    "engraving sample budget exceeded, use wider or shorter strokes".into(),
                );
            }
            for i in 0..=n {
                if i % 128 == 0 {
                    crate::operation::checkpoint()?;
                }
                let p = a.lerp(b, i as f32 / n.max(1) as f32).round().as_ivec2();
                for x in p.x - band..=p.x + band {
                    for y in p.y - band..=p.y + band {
                        let key = (x, y);
                        let d = dist(point(key), seg) / radius;
                        if d <= 1. + 2.2 / cells {
                            grid.entry(key)
                                .and_modify(|old| *old = old.min(d))
                                .or_insert(d);
                        }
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
        let mut vertices = HashMap::new();
        for (&(x, y), &d) in &grid {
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
    fn cut(
        &self,
        s: &Scene,
        k: &str,
        product: &mut Built,
        plane: Plane,
        segments: &[Segment],
    ) -> Res<f32> {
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
        for (i, &[p, r]) in segments.iter().enumerate() {
            if !contains(p, &boundary)
                || boundary.iter().any(|&[a, b]| {
                    crosses([a, b], [p, r])
                        || dist(p, [a, b])
                            .min(dist(r, [a, b]))
                            .min(dist(a, [p, r]))
                            .min(dist(b, [p, r]))
                            <= self.radius + self.margin + eps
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
        let samples = if faces.is_err() {
            faces = triangulate(&contours.uv, &patch.rim, &contours.creases);
            &contours
        } else {
            &reduced
        };
        let faces = faces?;
        if m.indices.len() / 3 - patch.remove.len() + faces.len() > MAX_FACES {
            return Err("runecut exceeds face budget".into());
        }
        let mut draw = s.get(k)?.draw(s);
        draw.mesh = Arc::new(m.clone());
        draw.matrix = Mat4::IDENTITY;
        let items = [draw];
        let tree = crate::rays::Tree::new(&items)?;
        let mut min_wall = f32::INFINITY;
        let mut pts = patch.points;
        let mut probe = |p: Vec3| -> Res<()> {
            let n = plane.n;
            let hit = [
                Vec3::ZERO,
                plane.x * eps,
                -plane.x * eps,
                plane.y * eps,
                -plane.y * eps,
            ]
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
            min_wall = min_wall.min(wall);
            Ok(())
        };
        for &[a, b] in segments {
            for u in [a, (a + b) * 0.5, b] {
                probe(plane.at(u, patch.height))?;
            }
        }
        for (i, &uv) in contours.uv[pts.len()..].iter().enumerate() {
            if i % 512 == 0 {
                crate::operation::checkpoint()?;
            }
            probe(plane.at(uv, patch.height))?;
        }
        let contours = samples;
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
        for face in faces {
            let depths = face.map(|i| contours.levels[i]);
            let min = depths.into_iter().fold(1_f32, f32::min);
            let max = depths.into_iter().fold(0_f32, f32::max);
            let tag = if min == 1. {
                start_tag
            } else {
                let j = if max <= 0.24 {
                    2
                } else if max <= 0.52 {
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
    k: &str,
    spec: &Spec,
    q: Quality,
    inputs: &mut Inputs,
    mut product: Built,
) -> Res<Built> {
    spec.opts.check(&[
        "face",
        "width",
        "depth",
        "wall",
        "margin",
        "kind",
        "wallmat",
        "enamel",
        "core",
        "copies",
        "offset",
        "quality",
        "chord",
        "turn",
        "importance",
        "pixel",
        "pixels",
        "span",
    ])?;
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
        let samples = adaptive(c.stops.clone(), quality, |t| Ok(vec![c.at(t)]))?;
        let points = samples.into_iter().map(|t| c.at(t)).collect::<Vec<_>>();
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
        min_wall = min_wall.min(cut.cut(s, k, &mut product, plane, &segments)?);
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
