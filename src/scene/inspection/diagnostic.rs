//! Local numerical diagnostics. A heat pixel and a probe share the same
//! measurement, unit, threshold and visibility test.
use super::*;
use rayon::prelude::*;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Metric {
    Stretch,
    Density,
    Flipped,
    Thickness,
    Curvature,
    Strain,
    Overdraw,
    Seams,
    Aliasing,
    Budget,
}
const META: [(&str, &str, [&str; 2]); 10] = [
    (
        "stretch",
        "axis_ratio",
        [
            "Unwrap with a seam near the long edge",
            "Straighten or split the distorted island",
        ],
    ),
    (
        "density",
        "texels/m",
        [
            "Rescale the island to match the adjacent density",
            "Allocate more atlas space to the feature",
        ],
    ),
    (
        "flipped",
        "backface_or_inverted",
        [
            "Check winding and vertex normals on this triangle",
            "Check for an open shell or a camera inside the part",
        ],
    ),
    (
        "thickness",
        "m",
        [
            "Move the opposing surface outward",
            "Close openings or adjust the section before measuring",
        ],
    ),
    (
        "curvature",
        "degrees",
        [
            "Add bevel segments along the abrupt edge",
            "Inspect the smooth shading angle and neighboring faces",
        ],
    ),
    (
        "strain",
        "percent",
        [
            "Adjust joint influences near the stretched edge",
            "Insert support loops or reduce the bend angle",
        ],
    ),
    (
        "overdraw",
        "layers",
        [
            "Remove hidden duplicate or interior layers",
            "Split opaque occluders from detailed shells",
        ],
    ),
    (
        "seams",
        "uv_split",
        [
            "Move the seam behind the feature",
            "Match adjacent UV borders and increase padding",
        ],
    ),
    (
        "aliasing",
        "texels/pixel",
        [
            "Use a lower-frequency texture or filtered mip level",
            "Increase output resolution or sampling",
        ],
    ),
    (
        "budget",
        "percent",
        [
            "Reduce this source mesh or create a lower level of detail",
            "Partition the mesh at material or rigid boundaries",
        ],
    ),
];

impl Metric {
    pub const ALL: [Self; 10] = [
        Self::Stretch,
        Self::Density,
        Self::Flipped,
        Self::Thickness,
        Self::Curvature,
        Self::Strain,
        Self::Overdraw,
        Self::Seams,
        Self::Aliasing,
        Self::Budget,
    ];
    pub fn name(self) -> &'static str {
        META[self as usize].0
    }
    pub fn parse(s: &str) -> Res<Self> {
        Self::ALL
            .into_iter()
            .find(|m| m.name() == s)
            .ok_or_else(|| format!("unknown diagnostic {s:.40}"))
    }
    fn threshold(self, p: &Parameters) -> (&'static str, f32) {
        match self {
            Self::Stretch => (">", 1.5),
            Self::Density => ("outside_half_to_double", p.texels as f32),
            Self::Flipped | Self::Seams => (">", 0.),
            Self::Thickness => ("<", p.thin),
            Self::Curvature => (">", 45.),
            Self::Strain => ("abs_gt", 10.),
            Self::Overdraw => (">", 4.),
            Self::Aliasing => (">", 2.),
            Self::Budget => (">", 100.),
        }
    }
    fn describe(self, p: &Parameters) -> Value {
        let (name, unit, repairs) = META[self as usize];
        let (op, limit) = self.threshold(p);
        json!({"metric":name,"unit":unit,"test":op,"threshold":limit,"repairs":repairs})
    }
}

#[derive(Clone, Copy)]
pub(super) struct Parameters {
    pub texels: usize,
    pub thin: f32,
    pub budget: usize,
}
impl Parameters {
    pub fn from(lock: &Lock) -> Self {
        Self {
            texels: lock.texels,
            budget: lock.budget,
            thin: 0.002,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct LocalEdges {
    bend: f32,
    splits: u8,
}

/// Match vertices by exact source position rather than GPU index, which
/// intentionally duplicates vertices along UV and normal discontinuities.
fn build_edges(w: &World, rest: &[Draw], slots: &[usize], count: usize) -> Vec<LocalEdges> {
    let mut result = vec![LocalEdges::default(); count];
    let mut edges = Vec::with_capacity(3 * count);
    let mut keys = HashMap::new();
    for &slot in slots {
        let d = &w.items[slot];
        let (_, first, _) = w.ranges[slot];
        let source = if rest[slot].mesh.positions.len() == d.mesh.positions.len() {
            &rest[slot]
        } else {
            d
        };
        let weld = source
            .mesh
            .positions
            .iter()
            .map(|&p| {
                let next = keys.len() as u32;
                *keys.entry(surface::key(p)).or_insert(next)
            })
            .collect::<Vec<_>>();
        for (face, v) in d.mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            for k in 0..3 {
                let a = weld[v[k] as usize];
                let b = weld[v[(k + 1) % 3] as usize];
                let side = (((first + face) * 3 + k) as u32) * 2 + u32::from(a > b);
                edges.push((a.min(b), a.max(b), side));
            }
        }
    }
    // Material runs export separate Draws, but they are adjacent on the
    // source. Match their welded edges before measuring seams or dihedrals.
    drop(keys);
    edges.sort_unstable();
    let read = |key: u32| {
        let face = key as usize / 6;
        let side = (key as usize / 2) % 3;
        let slot = slots[slots.partition_point(|&i| w.ranges[i].1 <= face) - 1];
        let local = face - w.ranges[slot].1;
        let draw = &w.items[slot];
        let uv = draw.tri_uvs(local);
        let (mut a, mut b) = (uv[side], uv[(side + 1) % 3]);
        if key % 2 == 1 {
            std::mem::swap(&mut a, &mut b);
        }
        (a, b, w.face_normal(slot, local))
    };
    for pair in edges.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1) {
        let [(_, _, first), (_, _, second)] = pair else {
            continue;
        };
        let (u, v, n) = read(*first);
        let (s, t, m) = read(*second);
        let split = u.distance_squared(s) > 1e-12 || v.distance_squared(t) > 1e-12;
        let bend = n.dot(m).clamp(-1., 1.).acos().to_degrees();
        for &key in [first, second] {
            let e = &mut result[key as usize / 6];
            e.bend = e.bend.max(bend);
            if split {
                e.splits |= 1 << ((key / 2) % 3);
            }
        }
    }
    result
}

pub(super) struct Diagnostics<'a> {
    scene: &'a Scene,
    world: &'a World,
    rest: OnceLock<Vec<Draw>>,
    edges: Vec<OnceLock<Vec<LocalEdges>>>,
    map_sizes: Vec<Vec2>,
    source_tris: Vec<usize>,
    slots: Vec<Vec<usize>>,
    p: Parameters,
}

#[derive(Clone, Copy)]
struct Reading {
    value: Option<f32>,
    severity: f32,
    flagged: bool,
}
impl Reading {
    fn new(value: f32, severity: f32, flagged: bool) -> Self {
        if !value.is_finite() || !severity.is_finite() {
            return Self::missing();
        }
        Self {
            value: Some(value),
            severity: severity.clamp(0., 1.),
            flagged,
        }
    }
    fn missing() -> Self {
        Self {
            value: None,
            severity: 1.,
            flagged: true,
        }
    }
    fn color(self) -> u32 {
        if self.value.is_none() {
            return 0xc352b3;
        }
        let scale = [
            vec3(31., 76., 132.),
            vec3(49., 157., 170.),
            vec3(239., 201., 83.),
            vec3(233., 102., 55.),
            vec3(163., 23., 58.),
        ];
        let f = self.severity * 4.;
        let k = (f as usize).min(3);
        let c = scale[k].lerp(scale[k + 1], f - k as f32).round();
        crate::media::pack_rgb(c.x as u8, c.y as u8, c.z as u8)
    }
}

fn dimensions(d: &Draw, nominal: usize) -> Vec2 {
    d.mat
        .textures()
        .max_by_key(|t| t.width as u64 * t.height as u64)
        .map_or(Vec2::splat(nominal as f32), |t| {
            vec2(t.width as f32, t.height as f32)
        })
}

/// Largest and smallest singular values of a real 2x2 Jacobian. The
/// determinant quotient avoids cancellation on a very narrow island.
fn axes(x: Vec2, y: Vec2) -> (f32, f32) {
    let trace = x.length_squared() + y.length_squared();
    let determinant = x.perp_dot(y).abs();
    let major = ((trace
        + (trace * trace - 4. * determinant * determinant)
            .max(0.)
            .sqrt())
        * 0.5)
        .sqrt();
    (major, determinant / major)
}

impl<'a> Diagnostics<'a> {
    pub fn new(s: &'a Scene, world: &'a World, p: Parameters) -> Self {
        let mut slots = vec![Vec::new(); s.objects.len()];
        for (i, (source, _, _)) in world.ranges.iter().copied().enumerate() {
            slots[source].push(i);
        }
        let map_sizes = world
            .items
            .iter()
            .map(|d| dimensions(d, p.texels))
            .collect();
        Self {
            scene: s,
            world,
            p,
            rest: OnceLock::new(),
            map_sizes,
            slots,
            source_tris: s.objects.values().map(|o| o.tris()).collect(),
            edges: (0..s.objects.len()).map(|_| OnceLock::new()).collect(),
        }
    }
    fn rest(&self) -> &[Draw] {
        self.rest.get_or_init(|| self.scene.items())
    }
    fn measure(&self, metric: Metric, hit: Sample, pixel: Vec2) -> Reading {
        let w = self.world;
        let obj = hit.slot as usize;
        let face = hit.face as usize;
        let draw = &w.items[obj];
        let projection = w.projection;
        let [a, b, c] = draw.tri_world(face);
        let (e, f) = (b - a, c - a);
        let area = e.cross(f).length();
        if area <= 1e-20 {
            return Reading::missing();
        }
        let value = match metric {
            Metric::Stretch | Metric::Density | Metric::Aliasing => {
                let resolution = self.map_sizes[obj];
                let [u, v, z] = draw.tri_uvs(face).map(|v| v * resolution);
                let (s, t) = (v - u, z - u);
                if metric == Metric::Density {
                    (s.perp_dot(t).abs() / area).sqrt()
                } else if metric == Metric::Stretch {
                    let len = e.length();
                    let du = s / len;
                    let dv = (t - du * e.dot(f) / len) * (len / area);
                    let (major, minor) = axes(du, dv);
                    major / minor
                } else {
                    // Differentiate perspective rays at the hit in the
                    // triangle plane, including minification at grazing views.
                    let point = hit.pos(draw);
                    let normal = e.cross(f) / area;
                    let (_, primary_dir) = projection.ray(pixel);
                    let primary_dot = primary_dir.dot(normal);
                    if primary_dot.abs() <= 1e-12 {
                        return Reading::missing();
                    }
                    let derivative = |offset: Vec2| -> Option<Vec2> {
                        let (origin, direction) = projection.ray(pixel + offset);
                        let denom = direction.dot(normal);
                        if denom * primary_dot <= 0. || denom.abs() <= 1e-12 {
                            return None;
                        }
                        let distance = (point - origin).dot(normal) / denom;
                        if !distance.is_finite() || distance <= 0. {
                            return None;
                        }
                        let q = origin + direction * distance - point;
                        let b = q.cross(f).dot(normal) / area;
                        let c = e.cross(q).dot(normal) / area;
                        Some(s * b + t * c)
                    };
                    let (Some(dx), Some(dy)) = (derivative(Vec2::X), derivative(Vec2::Y)) else {
                        return Reading::missing();
                    };
                    axes(dx, dy).0
                }
            }
            Metric::Flipped => {
                let geometric = w.face_normal(obj, face);
                let (_, dir) = projection.ray(pixel);
                f32::from(geometric.dot(w.normal(hit)) <= 0. || geometric.dot(dir) >= 0.)
            }
            Metric::Thickness => {
                let face_n = w.face_normal(obj, face);
                let (_, dir) = projection.ray(pixel);
                let p = hit.pos(draw);
                let march = |inward: Vec3| -> Option<f32> {
                    let mut distance = epsilon(p);
                    for _ in 0..32 {
                        let next = w.cast(p + inward * distance, inward, f32::INFINITY)?;
                        distance += next.distance;
                        let next_slot = next.slot as usize;
                        if w.ranges[next_slot].0 == w.ranges[obj].0
                            && (next.slot != hit.slot || next.face != hit.face)
                        {
                            if w.face_normal(next_slot, next.face as usize).dot(inward) <= 0. {
                                return None;
                            }
                            return Some(distance);
                        }
                        distance += epsilon(p + inward * distance);
                    }
                    None
                };
                let measured = march(-face_n)
                    .or_else(|| (face_n.dot(dir) > 0.).then(|| march(face_n)).flatten());
                return match measured {
                    Some(distance) => Reading::new(
                        distance,
                        1. - distance / (2. * self.p.thin),
                        distance < self.p.thin,
                    ),
                    None => Reading::missing(),
                };
            }
            Metric::Curvature | Metric::Seams => {
                let (source, first, _) = w.ranges[obj];
                let edge_data = self.edges[source].get_or_init(|| {
                    build_edges(
                        w,
                        self.rest(),
                        &self.slots[source],
                        self.source_tris[source],
                    )
                })[first + face];
                if metric == Metric::Curvature {
                    edge_data.bend
                } else {
                    let v = [a, b, c].map(|point| projection.project(point).map(|q| q.truncate()));
                    let seam = (0..3).any(|i| {
                        if edge_data.splits & (1 << i) == 0 {
                            return false;
                        }
                        let (Some(p), Some(q)) = (v[i], v[(i + 1) % 3]) else {
                            return false;
                        };
                        let axis = q - p;
                        let t = ((pixel - p).dot(axis) / axis.length_squared().max(1e-16))
                            .clamp(0., 1.);
                        (pixel - p - axis * t).length_squared() <= 2.25
                    });
                    f32::from(seam)
                }
            }
            Metric::Strain => {
                let rest = &self.rest()[obj];
                if face >= rest.mesh.indices.len() / 3 {
                    return Reading::missing();
                }
                let mut before = rest.tri_world(face);
                if rest.mesh.indices[face * 3 + 1] == draw.mesh.indices[face * 3 + 2] {
                    before.swap(1, 2);
                }
                let after = [a, b, c];
                let mut peak = 0f32;
                for i in 0..3 {
                    let j = (i + 1) % 3;
                    let baseline = before[i].distance(before[j]);
                    if baseline < 1e-12 {
                        return Reading::missing();
                    }
                    let strain = (after[i].distance(after[j]) / baseline - 1.) * 100.;
                    if strain.abs() > peak.abs() {
                        peak = strain;
                    }
                }
                peak
            }
            Metric::Overdraw => {
                let mut n = 0;
                w.layers(pixel, 65, |_| n += 1);
                if n > 64 {
                    return Reading::missing();
                }
                n as f32
            }
            Metric::Budget => {
                100. * self.source_tris[w.ranges[obj].0] as f32 / self.p.budget as f32
            }
        };
        let (op, threshold) = metric.threshold(&self.p);
        let marked = match op {
            "outside_half_to_double" => value < threshold * 0.5 || value > threshold * 2.,
            "abs_gt" => value.abs() > threshold,
            _ => value > threshold,
        };
        let severity = match metric {
            Metric::Stretch => value.log2() / 1.5,
            Metric::Density => {
                if value > 0. {
                    (value / threshold).log2().abs() / 2.
                } else {
                    1.
                }
            }
            Metric::Flipped | Metric::Seams => value,
            Metric::Curvature => value / 90.,
            _ => value.abs() / (2. * threshold),
        };
        Reading::new(value, severity, marked)
    }
    pub fn probe(&self, s: &Scene, metric: Metric, pixel: Vec2, depth: usize) -> Res<Value> {
        let hit = self
            .world
            .pick(pixel, depth)
            .ok_or("no surface at this pixel and layer")?;
        let mut result = self.describe_hit(s, metric, pixel, hit)?;
        result["layer"] = json!(depth);
        result["visible"] = json!(depth == 0);
        Ok(result)
    }
    pub fn probe_mark(&self, s: &Scene, metric: Metric, m: &Mark) -> Res<Value> {
        let (hit, pixel, visible) = m.surface(s, self.world)?;
        let mut result = self.describe_hit(s, metric, pixel, hit)?;
        result["visible"] = json!(visible);
        result["note"] = json!(m.note);
        Ok(result)
    }
    fn describe_hit(&self, s: &Scene, metric: Metric, pixel: Vec2, hit: Sample) -> Res<Value> {
        let reading = self.measure(metric, hit, pixel);
        let index = hit.slot as usize;
        let name = &self.world.names[index];
        let draw = &self.world.items[index];
        let mut result = metric.describe(&self.p);
        result["pixel"] = json!(pixel.to_array());
        result["value"] = json!(reading.value);
        result["flagged"] = json!(reading.flagged);
        result["features"] = features(s, name, draw)?;
        result["anchor"] = Anchor::from_hit(s, self.world, hit)?.json();
        result["world_m"] = json!(hit.pos(draw).to_array());
        result["uv"] = json!(hit.uv(draw).to_array());
        result["map_size"] = json!(self.map_sizes[index].to_array());
        result["normal"] = json!(self.world.normal(hit).to_array());
        Ok(result)
    }
    pub fn heat(&self, metric: Metric, hits: &[Sample]) -> Res<(Vec<u32>, Value)> {
        let stop = crate::operation::token();
        stop.check()?;
        #[derive(Default)]
        struct Stats {
            valid: usize,
            unknown: usize,
            flagged: usize,
            peak: Option<(f32, usize)>,
            sum: f64,
        }
        let p = self.world.projection;
        // Prefer a measured repair site to an unresolved crossing. For an
        // equally severe region, point near the review target instead of the
        // first pixel on the silhouette or on the edge of the crop.
        let nominate = |stats: &mut Stats, score: f32, i: usize| {
            let (w, h) = p.size;
            let distance = |index: usize| {
                let x = (2 * (index % w) + 1).abs_diff(w);
                let y = (2 * (index / w) + 1).abs_diff(h);
                x * x + y * y
            };
            if stats.peak.is_none_or(|(best, previous)| {
                score > best || score == best && distance(i) < distance(previous)
            }) {
                stats.peak = Some((score, i));
            }
        };
        let mut pixels = vec![0x141820; hits.len()];
        let totals = pixels
            .par_chunks_mut(4096)
            .enumerate()
            .map(|(k, chunk)| {
                let mut stats = Stats::default();
                for (j, out) in chunk.iter_mut().enumerate() {
                    if j % 64 == 0 && stop.cancelled() {
                        break;
                    }
                    let i = k * 4096 + j;
                    let hit = hits[i];
                    if !hit.present() {
                        continue;
                    }
                    let reading = self.measure(metric, hit, p.pixel(i));
                    *out = reading.color();
                    if let Some(value) = reading.value {
                        stats.valid += 1;
                        stats.sum += value as f64;
                    } else {
                        stats.unknown += 1;
                    }
                    if reading.flagged {
                        stats.flagged += 1;
                        let score = reading.value.map_or(-1., |_| reading.severity);
                        nominate(&mut stats, score, i);
                    }
                }
                stats
            })
            .collect::<Vec<_>>();
        stop.check()?;
        let mut total = Stats::default();
        for chunk in totals {
            total.valid += chunk.valid;
            total.unknown += chunk.unknown;
            total.flagged += chunk.flagged;
            total.sum += chunk.sum;
            if let Some((score, i)) = chunk.peak {
                nominate(&mut total, score, i);
            }
        }
        let mut report = metric.describe(&self.p);
        report["valid_pixels"] = json!(total.valid);
        report["unresolved_pixels"] = json!(total.unknown);
        report["flagged_pixels"] = json!(total.flagged);
        report["mean"] = json!((total.valid > 0).then_some(total.sum / total.valid as f64));
        report["probe_pixel"] = json!(total.peak.map(|(_, i)| [i % p.size.0, i / p.size.0]));
        Ok((pixels, report))
    }
}
