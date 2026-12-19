//! Separate high-source trees prevent cross-part hits. A second BVH built
//! once for a group is diagnostic only: it shows where a non-exploded
//! projection would have sampled a neighboring object.
use super::*;
use crate::rays::Tree;
#[derive(Debug, Clone)]
pub(super) struct Pair {
    low: String,
    high: Vec<String>,
    cage: Option<String>,
    group: Option<String>,
}
impl Pair {
    pub(super) fn history_cost(&self) -> usize {
        384 + self.high.len() * 96
    }
    pub(super) fn includes(&self, name: &str) -> bool {
        self.low == name
            || self.high.iter().any(|s| s == name)
            || self.cage.as_deref() == Some(name)
    }
}
pub(super) fn define(s: &mut Scene, name: &str, args: &[&str]) -> Res<()> {
    id(name)?;
    if args == ["off"] {
        Arc::make_mut(&mut s.texturing)
            .pairs
            .remove(name)
            .ok_or("unknown projection pair")?;
        return Ok(());
    }
    let [low, high, opts @ ..] = args else {
        return Err("bakepair name low high [cage=id] [group=name]".into());
    };
    let opts = Options::parse(opts, &["cage", "group"])?;
    let target = s.get(low)?;
    let high = s.select(high)?;
    if high.len() > 256 || high.iter().any(|v| v == low) {
        return Err("select up to 256 high objects separate from receiver".into());
    }
    let cage = opts.get("cage");
    if let Some(c) = cage
        && (c == *low || high.iter().any(|v| v == c) || s.get(c)?.tris() != target.tris())
    {
        return Err("custom cage must be a distinct mesh with matching receiver face order".into());
    }
    let group = opts.get("group");
    if let Some(g) = group {
        id(g)?
    }
    if s.texturing.pairs.len() >= 256 && !s.texturing.pairs.contains_key(name) {
        return Err("256 bake pair limit".into());
    }
    Arc::make_mut(&mut s.texturing).pairs.insert(
        name.to_owned(),
        Pair {
            low: low.to_string(),
            high,
            cage: cage.map(String::from),
            group: group.map(String::from),
        },
    );
    Ok(())
}
const CHANNELS: [&str; 10] = [
    "normal",
    "color",
    "roughness",
    "metallic",
    "occlusion",
    "curvature",
    "thickness",
    "height",
    "id",
    "bent",
];
const NORMAL: usize = 0;
const COLOR: usize = 1;
const ROUGH: usize = 2;
const METAL: usize = 3;
const AO: usize = 4;
const CURVE: usize = 5;
const THICK: usize = 6;
const HEIGHT: usize = 7;
const ID: usize = 8;
const BENT: usize = 9;

struct Settings {
    size: u32,
    front: f32,
    back: f32,
    range: f32,
    pad: u32,
    side: u32,
    rays: u32,
    skew: f32,
    flip: bool,
    channels: [bool; 10],
}
impl Settings {
    fn parse(args: &[&str], apply: bool) -> Res<Self> {
        let [size, distance, opts @ ..] = args else {
            return Err("expected size distance_mm [channels=...]".into());
        };
        let opts = Options::parse(
            opts,
            &[
                "back", "range", "padding", "samples", "rays", "skew", "backface", "channels",
            ],
        )?;
        let front = bounded(distance, "distance_mm", 0.001, 1e6)? * 0.001;
        let back = opts.number("back", front * 1000., 0.001, 1e6)? * 0.001;
        let range = opts.number("range", front * 2000., 0.001, 1e6)? * 0.001;
        let side = match opts.get("samples").unwrap_or("1") {
            "1" => 1,
            "4" => 2,
            "9" => 3,
            _ => return Err("samples must be 1, 4 or 9".into()),
        };
        let flip = match opts.get("backface").unwrap_or("reject") {
            "reject" => false,
            "flip" => true,
            _ => return Err("backface expects reject|flip".into()),
        };
        let mut channels = [false; 10];
        match opts.get("channels") {
            Some("all") => channels.fill(true),
            None => channels[..if apply { 4 } else { 10 }].fill(true),
            Some(list) => {
                for name in list.split(',') {
                    let slot = CHANNELS
                        .iter()
                        .position(|&n| n == name)
                        .ok_or_else(|| format!("unknown projection channel {name:.32}"))?;
                    if channels[slot] {
                        return Err("repeated projection channel".into());
                    }
                    channels[slot] = true;
                }
            }
        }
        if apply && channels[4..].contains(&true) {
            return Err("multibake installs normal,color,roughness,metallic. Save other channels with texkit projection".into());
        }
        let size = image_size(size)?;
        let rays = opts.uint("rays", 8, 1, 64)?;
        let px = (size * size) as usize;
        if px * (channels.iter().filter(|&&flag| flag).count() * 4 + 7) > 224 << 20 {
            return Err("projection buffer limit 224 MiB, reduce size or channels".into());
        }
        let rays_per_sample = 3 + u32::from(channels[AO] || channels[BENT]) * rays;
        if px * (side * side * rays_per_sample) as usize > 80_000_000 {
            return Err("over 80M projection rays, reduce size, rays or supersampling".into());
        }
        Ok(Self {
            front,
            back,
            range,
            pad: opts.uint("padding", 4, 0, 32)?,
            size,
            rays,
            side,
            flip,
            skew: opts.number("skew", 0., 0., 1.)?,
            channels,
        })
    }
}
struct Map {
    image: Texture,
    miss: Vec<u8>,
}
struct ResultMaps {
    maps: [Option<Map>; 10],
    covered: Vec<u8>,
    wrong: Vec<u8>,
    nearby: Vec<u8>,
    misses: BTreeMap<usize, usize>,
    bad: usize,
    samples: u64,
}
impl ResultMaps {
    fn new(cfg: &Settings) -> Self {
        let n = (cfg.size * cfg.size) as usize;
        Self {
            maps: std::array::from_fn(|i| {
                cfg.channels[i].then(|| Map {
                    image: atlas::empty(cfg.size),
                    miss: vec![0; n],
                })
            }),
            covered: vec![0; n],
            wrong: vec![0; n],
            nearby: vec![0; n],
            misses: BTreeMap::new(),
            bad: 0,
            samples: 0,
        }
    }
    fn stats(&self, pair: &str, cfg: &Settings) -> String {
        let hits = self.covered.iter().filter(|&&v| v != 0).count();
        let wrong = self.wrong.iter().filter(|&&v| v != 0).count();
        let neighbors = self.nearby.iter().filter(|&&v| v != 0).count();
        let mut text = format!(
            "{pair} covered={hits} samples={} missed={} wrong_surface={wrong} filtered_neighbors={neighbors} padding={}",
            self.samples, self.bad, cfg.pad
        );
        for (i, m) in self.maps.iter().enumerate() {
            if let Some(map) = m {
                text += &format!(
                    " {}_miss={}",
                    CHANNELS[i],
                    map.miss.iter().filter(|&&v| v != 0).count()
                );
            }
        }
        if !self.misses.is_empty() {
            let mut faces = self.misses.iter().collect::<Vec<_>>();
            faces.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
            text += &format!(
                " missed_faces={:?}",
                faces.iter().take(8).map(|(f, _)| **f).collect::<Vec<_>>()
            );
            let primary = self
                .maps
                .iter()
                .enumerate()
                .any(|(i, m)| i != THICK && m.as_ref().is_some_and(|m| m.miss.contains(&255)));
            if primary || cfg.channels.iter().filter(|&&active| active).count() == 1 {
                text += &format!(
                    " expand cage locally or raise distance_mm above {:.4}",
                    cfg.front * 1000.
                );
            }
            if self.maps[THICK]
                .as_ref()
                .is_some_and(|m| m.miss.contains(&255))
            {
                text += &format!(
                    " check opposite surface and increase range above {:.4} mm",
                    cfg.range * 1000.
                );
            }
        }
        text
    }
    fn save(&self, name: &str, cfg: &Settings, out: &mut delivery::Output) -> Res<()> {
        for (i, m) in self.maps.iter().enumerate() {
            if let Some(map) = m {
                let kind = CHANNELS[i];
                put_png(out, &format!("{name}.{kind}.png"), cfg.size, &map.image.rgb)?;
                put_png(out, &format!("{name}.{kind}.miss.png"), cfg.size, &map.miss)?;
            }
        }
        for (tag, pixels) in [
            ("coverage", &self.covered),
            ("wrong_surface", &self.wrong),
            ("filtered_neighbors", &self.nearby),
        ] {
            put_png(out, &format!("{name}.{tag}.png"), cfg.size, pixels)?;
        }
        let mut pad = self.covered.clone();
        atlas::bleed_mask(&mut pad, cfg.size, cfg.size, cfg.pad);
        for (p, &v) in pad.iter_mut().zip(&self.covered) {
            *p = p.saturating_sub(v);
        }
        put_png(out, &format!("{name}.padding.png"), cfg.size, &pad)
    }
    fn install(self, s: &mut Scene, pair: &Pair) -> Res<()> {
        let mut material = s.materials[&s.objects[&pair.low].mat].clone();
        for (i, map) in self.maps.into_iter().enumerate() {
            if let Some(mut map) = map {
                if i == ROUGH || i == METAL {
                    map.image.compact_red()
                }
                let tex = Some(Arc::new(map.image));
                match i {
                    COLOR => {
                        material.color = [1.; 3];
                        material.texture = tex;
                    }
                    NORMAL => material.maps.normal = tex,
                    METAL => material.maps.metallic = tex,
                    ROUGH => material.maps.roughness = tex,
                    _ => return Err("unsupported material channel".into()),
                }
            }
        }
        if let (Some(a), Some(b)) = (&material.maps.roughness, &material.maps.metallic)
            && (a.width, a.height) != (b.width, b.height)
        {
            return Err("roughness/metallic size mismatch, bake both maps".into());
        }
        Arc::make_mut(&mut s.texturing).mapping.remove(&pair.low);
        assign(s, &pair.low, material)
    }
}

struct Group {
    tree: Tree,
    draws: Vec<Draw>,
    owners: Vec<usize>,
}
fn geometric_normal(d: &Draw, f: usize) -> Vec3 {
    d.face_normal(f) * d.matrix.determinant().signum()
}
fn interpolate(rows: [Vec3; 3], w: Vec3) -> Vec3 {
    rows[0] + (rows[1] - rows[0]) * w.y + (rows[2] - rows[0]) * w.z
}
fn texcoord(d: &Draw, face: usize, w: Vec3) -> Vec2 {
    let [a, b, c] = d.tri_uvs(face);
    a + (b - a) * w.y + (c - a) * w.z
}
fn texel_weights(d: &Draw, f: usize, cfg: &Settings) -> Option<[Vec3; 2]> {
    let [a, b, c] = d.tri_uvs(f).map(Vec2::as_dvec2);
    let e = b - a;
    let g = c - a;
    let area = e.perp_dot(g) * cfg.size as f64;
    if !area.is_finite() || area.abs() <= 1e-30 {
        return None;
    }
    let inv = area.recip();
    let dx = (DVec3::new(e.y - g.y, g.y, -e.y) * inv).as_vec3();
    let dy = (DVec3::new(g.x - e.x, -g.x, e.x) * inv).as_vec3();
    (dx.is_finite() && dy.is_finite()).then_some([dx, dy])
}

#[derive(Default)]
struct SampleAccum {
    sum: [Vec3; 10],
    seen: [u32; 10],
    miss: [bool; 10],
    wrong: bool,
    nearby: bool,
    samples: u32,
}

struct PixelOut {
    rgb: [[u8; 3]; 10],
    miss: [bool; 10],
    has: [bool; 10],
    wrong: bool,
    nearby: bool,
    failed: bool,
    samples: u32,
}

struct Projection<'a> {
    cfg: &'a Settings,
    low: Draw,
    cage: Option<Draw>,
    high: Vec<Draw>,
    tree: Tree,
    normals: Mat3,
    transform: Mat3,
    curves: Vec<atlas::Curvature>,
    group: Option<&'a Group>,
    owner: usize,
}

impl<'a> Projection<'a> {
    fn new(
        s: &Scene,
        pair: &Pair,
        cfg: &'a Settings,
        group: Option<&'a Group>,
        owner: usize,
    ) -> Res<Self> {
        let low = s.get(&pair.low)?.draw(s);
        atlas::preflight(&[(pair.low.clone(), low.clone())], cfg.size, cfg.pad)?;
        let cage = pair
            .cage
            .as_ref()
            .map(|id| s.get(id).map(|o| o.draw(s)))
            .transpose()?;
        if cage
            .as_ref()
            .is_some_and(|c| c.mesh.indices.len() != low.mesh.indices.len())
        {
            return Err("cage face order no longer matches low".into());
        }
        let high = pair
            .high
            .iter()
            .map(|name| s.get(name).map(|o| o.draw(s)))
            .collect::<Res<Vec<_>>>()?;
        let tree = Tree::new(&high)?;
        let curves = if cfg.channels[CURVE] {
            high.iter()
                .map(atlas::Curvature::new)
                .collect::<Res<Vec<_>>>()?
        } else {
            vec![]
        };
        let transform = Mat3::from_mat4(low.matrix);
        let normals = low.normal_matrix();
        Ok(Self {
            cfg,
            low,
            cage,
            high,
            tree,
            normals,
            transform,
            curves,
            group,
            owner,
        })
    }
    fn sample_pixel(&self, f: usize, w: Vec3, budget: &mut u64) -> Option<PixelOut> {
        let cfg = self.cfg;
        let sides = cfg.side;
        let mut acc = SampleAccum::default();
        if sides == 1 {
            self.accumulate(f, w, budget, &mut acc);
        } else {
            let mut sampled = false;
            if let Some(offsets) = texel_weights(&self.low, f, cfg) {
                for x in 0..sides {
                    for y in 0..sides {
                        if *budget == 0 {
                            return None;
                        }
                        let delta = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / sides as f32 - 0.5;
                        let sw = w + offsets[0] * delta.x + offsets[1] * delta.y;
                        if !sw.is_finite() || sw.min_element() < 0. {
                            continue;
                        }
                        sampled = true;
                        self.accumulate(f, sw, budget, &mut acc);
                    }
                }
            }
            if !sampled {
                self.accumulate(f, w, budget, &mut acc);
            }
        }
        if *budget == 0 {
            return None;
        }
        let mut rgb = [[0u8; 3]; 10];
        let mut miss = [false; 10];
        let mut has = [false; 10];
        let mut failed = false;
        for (kind, &active) in cfg.channels.iter().enumerate() {
            if !active {
                continue;
            }
            if acc.miss[kind] || acc.seen[kind] == 0 {
                miss[kind] = true;
                failed = true;
                if acc.seen[kind] == 0 {
                    continue;
                }
            }
            let value = acc.sum[kind] / (acc.seen[kind] as f32);
            rgb[kind] = match kind {
                NORMAL | BENT => unit(value.normalize_or(Vec3::Z) * 0.5 + 0.5),
                COLOR => atlas::srgb(value),
                _ => unit(value),
            };
            has[kind] = true;
        }
        Some(PixelOut {
            rgb,
            miss,
            has,
            wrong: acc.wrong,
            nearby: acc.nearby,
            failed,
            samples: acc.samples,
        })
    }
    fn bake(&self) -> Res<ResultMaps> {
        let cfg = self.cfg;
        let items = [("receiver".into(), self.low.clone())];
        let mut output = ResultMaps::new(cfg);
        let mut mask = std::mem::take(&mut output.covered);
        let ok = atlas::parallel_raster(
            &items,
            cfg.size,
            &mut mask,
            128,
            16384,
            256,
            400_000_000,
            |_, f, w, budget| self.sample_pixel(f, w, budget),
            |i, f, p| {
                output.samples += u64::from(p.samples);
                if p.wrong {
                    output.wrong[i] = 255;
                }
                if p.nearby {
                    output.nearby[i] = 255;
                }
                for (kind, map) in output.maps.iter_mut().enumerate() {
                    let Some(map) = map else { continue };
                    if p.miss[kind] {
                        map.miss[i] = 255;
                    }
                    if p.has[kind] {
                        map.image.rgb.as_chunks_mut::<3>().0[i] = p.rgb[kind];
                    }
                }
                if p.failed {
                    output.bad += 1;
                    *output.misses.entry(f).or_insert(0) += 1;
                }
            },
        )?;
        if !ok {
            return Err("curvature work limit, reduce range or sample count".into());
        }
        let mut scratch = Vec::with_capacity(if cfg.pad > 0 { mask.len() } else { 0 });
        for (kind, map) in output.maps.iter_mut().enumerate() {
            let Some(map) = map else { continue };
            crate::operation::checkpoint()?;
            if kind == NORMAL || kind == BENT {
                for (rgb, &v) in map.image.rgb.as_chunks_mut::<3>().0.iter_mut().zip(&mask) {
                    if v == 0 {
                        *rgb = [128, 128, 255]
                    }
                }
            }
            if cfg.pad > 0 {
                scratch.clear();
                scratch.extend_from_slice(&mask);
                atlas::bleed_in_place(&mut map.image, &mut scratch, cfg.pad);
            }
        }
        output.covered = mask;
        Ok(output)
    }
    fn accumulate(&self, f: usize, w: Vec3, budget: &mut u64, acc: &mut SampleAccum) {
        let cfg = self.cfg;
        acc.samples += 1;
        let low = &self.low;
        let vertices = low.tri_world(f);
        let p = interpolate(vertices, w);
        let corner_n = low.mesh.indices.as_chunks::<3>().0[f]
            .map(|i| Vec3::from(low.mesh.normals[i as usize]));
        let low_n = (self.normals * interpolate(corner_n, w)).normalize_or(Vec3::Z);
        let face = (vertices[1] - vertices[0])
            .cross(vertices[2] - vertices[0])
            .normalize_or(low_n)
            * self.transform.determinant().signum();
        let dir = low_n.lerp(face, cfg.skew).normalize_or(low_n);
        let (start, axis, front) = if let Some(cage) = &self.cage {
            let c = interpolate(cage.tri_world(f), w);
            let v = c - p;
            if v.dot(dir) <= 0. {
                acc.miss.fill(true);
                return;
            }
            let dist = v.length().min(cfg.front);
            let ray = v.normalize_or(dir).lerp(face, cfg.skew).normalize_or(dir);
            (p + ray * dist, ray, dist)
        } else {
            (p + dir * cfg.front, dir, cfg.front)
        };
        let limit = front + cfg.back;
        if let Some(group) = self.group
            && let Some(any) = group.tree.cast(&group.draws, start, -axis, limit)
            && group.owners[any.object] != self.owner
        {
            acc.nearby = true;
        }
        let Some(hit) = self.tree.cast(&self.high, start, -axis, limit) else {
            acc.miss.fill(true);
            return;
        };
        let src = &self.high[hit.object];
        let mut n = hit.normal;
        if geometric_normal(src, hit.face).dot(axis) <= 0. {
            acc.wrong = true;
            if !cfg.flip {
                acc.miss.fill(true);
                return;
            }
            n = -n;
        }
        let uv = texcoord(src, hit.face, hit.weights);
        let point = start - axis * hit.distance;
        let basis = view::tangent_frame(&low.mesh, f, low_n, self.transform);
        let mut add = |kind: usize, v: Vec3| {
            if cfg.channels[kind] && v.is_finite() && (kind != ID || acc.seen[kind] == 0) {
                acc.seen[kind] += 1;
                acc.sum[kind] += v;
            }
        };
        let oriented = if let Some(tex) = &src.mat.maps.normal {
            let frame = view::tangent_frame(&src.mesh, hit.face, n, Mat3::from_mat4(src.matrix));
            (frame * (view::sample_map(tex, uv, false) * 2. - 1.)).normalize_or(n)
        } else {
            n
        };
        if oriented.dot(low_n) <= 0. && cfg.channels[NORMAL] {
            acc.wrong = true;
            acc.miss[NORMAL] = true;
        } else {
            add(NORMAL, basis.transpose() * oriented)
        }
        if cfg.channels[COLOR] {
            add(COLOR, atlas::albedo(src, hit.face, hit.weights))
        }
        add(
            ID,
            Vec3::from(atlas::label(hit.object).map(|c| c as f32 / 255.)),
        );
        add(
            HEIGHT,
            Vec3::splat(
                0.5 + 0.5 * (front - hit.distance)
                    / if hit.distance > front {
                        cfg.back
                    } else {
                        cfg.front
                    },
            ),
        );
        for (slot, tex, factor) in [
            (ROUGH, &src.mat.maps.roughness, src.mat.roughness),
            (METAL, &src.mat.maps.metallic, src.mat.metallic),
        ] {
            if cfg.channels[slot] {
                add(
                    slot,
                    Vec3::splat(
                        tex.as_ref()
                            .map_or(factor, |t| view::sample_map(t, uv, false).x),
                    ),
                )
            }
        }
        if cfg.channels[CURVE] {
            if let Some([dark, bright]) = self.curves[hit.object].sample(
                &src.mesh,
                hit.face,
                hit.weights,
                cfg.range,
                1.,
                budget,
            ) {
                add(CURVE, Vec3::splat(0.5 + 0.5 * (bright - dark)))
            } else {
                *budget = 0;
                return;
            }
        }
        let epsilon = (point.abs().max_element() * f32::EPSILON * 4.)
            .max(cfg.range * 1e-5)
            .max(1e-7);
        if cfg.channels[THICK] {
            if let Some(opposite) = self
                .tree
                .cast(&self.high, point - n * epsilon, -n, cfg.range)
            {
                if opposite.object != hit.object
                    || geometric_normal(src, opposite.face).dot(n) >= 0.
                {
                    acc.wrong = true;
                    acc.miss[THICK] = true;
                } else {
                    add(
                        THICK,
                        Vec3::splat(((opposite.distance + epsilon) / cfg.range).min(1.)),
                    )
                }
            } else {
                acc.miss[THICK] = true;
            }
        }
        if cfg.channels[AO] || cfg.channels[BENT] {
            let x = n.any_orthonormal_vector();
            let y = n.cross(x);
            let mut open = 0u32;
            let mut bent = Vec3::ZERO;
            for i in 0..cfg.rays {
                let r2 = (i as f32 + 0.5) / cfg.rays as f32;
                let (s, c) = (i as f32 * 2.3999631).sin_cos();
                let ray = n * (1. - r2).sqrt() + (x * c + y * s) * r2.sqrt();
                if self
                    .tree
                    .cast(&self.high, point + n * epsilon, ray, cfg.range)
                    .is_none()
                {
                    open += 1;
                    bent += ray
                }
            }
            add(AO, Vec3::splat(open as f32 / cfg.rays as f32));
            add(BENT, basis.transpose() * bent.normalize_or(n));
        }
    }
}
fn unit(v: Vec3) -> [u8; 3] {
    v.to_array().map(|x| (x.clamp(0., 1.) * 255.).round() as u8)
}

fn run(
    s: &Scene,
    selector: &str,
    args: &[&str],
    mut target: Option<&mut Scene>,
    mut output: Option<&mut delivery::Output>,
) -> Res<String> {
    crate::operation::stage("projection");
    let cfg = Settings::parse(args, target.is_some())?;
    let pairs = s
        .texturing
        .pairs
        .iter()
        .filter(|(name, p)| {
            if let Some(group) = selector.strip_prefix('@') {
                p.group.as_deref() == Some(group)
            } else {
                *name == selector
            }
        })
        .collect::<Vec<_>>();
    if pairs.is_empty() {
        return Err("unknown pair or @group, define bakepair first".into());
    }
    if pairs.len() * (cfg.size * cfg.size) as usize > 16_777_216 {
        return Err("projection group exceeds 16 megapixels".into());
    }
    let rays = 1
        + u64::from(pairs.len() > 1)
        + u64::from(cfg.channels[THICK])
        + u64::from(cfg.channels[AO] || cfg.channels[BENT]) * u64::from(cfg.rays);
    if pairs.len() as u64 * u64::from(cfg.size * cfg.size) * u64::from(cfg.side * cfg.side) * rays
        > 80_000_000
    {
        return Err("group exceeds 80M rays, reduce size, rays, samples or group count".into());
    }
    let mut sources = HashSet::new();
    let mut receivers = HashSet::new();
    let mut draws = Vec::new();
    let mut owners = Vec::new();
    let mut faces = 0;
    for (owner, (_, pair)) in pairs.iter().enumerate() {
        single_material(s, &pair.low)?;
        if !receivers.insert(&pair.low) {
            return Err("one receiver per exploded pair".into());
        }
        for id in &pair.high {
            single_material(s, id)?;
            if !sources.insert(id) {
                return Err(format!("high {id} assigned to multiple receivers"));
            }
            let obj = s.get(id)?;
            faces += obj.tris();
            if faces > 524288 {
                return Err("projection exceeds 524288 source triangles".into());
            }
            draws.push(obj.draw(s));
            owners.push(owner);
        }
    }
    if let Some(name) = sources.intersection(&receivers).next() {
        return Err(format!("{name}: high must be separate from receivers"));
    }
    let group = if pairs.len() > 1 {
        Some(Group {
            tree: Tree::new(&draws)?,
            draws,
            owners,
        })
    } else {
        None
    };
    let mut info = Vec::new();
    let mut summary = String::new();
    // Projection passes are independent. Limit temporary image storage to
    // 32 MiB per wave or one large receiver. Keep manifest, errors and material
    // installation in name order regardless of worker completion order.
    use rayon::prelude::*;
    let bytes = cfg.size as usize
        * cfg.size as usize
        * (1 + 4 * cfg.channels.iter().filter(|&&v| v).count());
    let width = if pairs.len() * cfg.size as usize * cfg.size as usize >= 32768 && pairs.len() > 1 {
        ((32 << 20) / bytes)
            .clamp(1, 4)
            .min(rayon::current_num_threads())
    } else {
        1
    };
    let token = crate::operation::token();
    for (wave, block) in pairs.chunks(width).enumerate() {
        crate::operation::checkpoint()?;
        let project = |index: usize| -> Res<ResultMaps> {
            token.check()?;
            let owner = wave * width + index;
            let pass = Projection::new(s, block[index].1, &cfg, group.as_ref(), owner)?;
            pass.bake()
        };
        let results: Vec<_> = if block.len() == 1 {
            vec![project(0)]
        } else {
            (0..block.len())
                .into_par_iter()
                .map(|i| token.on_worker(|| project(i)))
                .collect()
        };
        for (&(name, pair), baked) in block.iter().zip(results) {
            let baked = baked?;
            crate::operation::checkpoint()?;
            let report = baked.stats(name, &cfg);
            if summary.len() < 30000 {
                if !summary.is_empty() {
                    summary.push('\n')
                }
                summary += &report
            }
            if let Some(out) = output.as_deref_mut() {
                baked.save(name, &cfg, out)?;
                let colors = pair
                    .high
                    .iter()
                    .enumerate()
                    .map(|(i, id)| json!({"id":id,"rgb":atlas::label(i)}))
                    .collect::<Vec<_>>();
                info.push(
                json!({"name":name,"low":pair.low,"high":colors,"cage":pair.cage,"group":pair.group,
                "missed_faces":baked.misses,"report":report,"approved":baked.bad==0}),
            );
            }
            if let Some(dst) = target.as_deref_mut() {
                if baked.bad > 0 {
                    let face = baked
                        .misses
                        .iter()
                        .max_by_key(|(_, v)| *v)
                        .map(|(k, _)| *k)
                        .unwrap_or(0);
                    return Err(format!(
                        "{name}: missed={} face={face} expand cage there or increase distance_mm, inspect texkit projection. {report}",
                        baked.bad
                    ));
                }
                baked.install(dst, pair)?;
            }
        }
    }
    if let Some(out) = output {
        put_json(
            out,
            "manifest.json",
            &json!({"schema":"joltcad.projection.v1","size":cfg.size,"padding":cfg.pad,"pairs":info,
            "range_mm":cfg.range*1000.,"front_mm":cfg.front*1000.,"back_mm":cfg.back*1000.,"samples":cfg.side*cfg.side,
            "channels":CHANNELS.iter().enumerate().filter_map(|(i,s)|cfg.channels[i].then_some(s)).collect::<Vec<_>>(),
            "encoding":"sRGB color. Linear data, tangent normals, signed midpoint height/curvature. Thickness uses range_mm. White miss pixels must be reviewed."}),
        )?;
    }
    Ok(summary)
}
pub(super) fn check(s: &Scene, selector: &str, args: &[&str]) -> Res<String> {
    run(s, selector, args, None, None)
}
pub(super) fn apply(s: &mut Scene, selector: &str, args: &[&str]) -> Res<()> {
    let source = s.clone();
    run(&source, selector, args, Some(s), None).map(|_| ())
}
pub(super) fn write(
    s: &Scene,
    selector: &str,
    args: &[&str],
    out: &mut delivery::Output,
) -> Res<String> {
    run(s, selector, args, None, Some(out))
}
