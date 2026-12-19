//! Remap architectural trim bands without rebuilding meshes and inspect painted
//! seams by pairing edges in local space, independent of UV cuts or rig poses.
use super::{Res, Scene, scalar};
use crate::{Material, Mesh, Texture, atlas, surface, view};
use glam::{DVec2, Vec2, Vec3};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub(crate) const PAINT_GUIDE: &str = "Finish geometry. unwrap ID 1024 4 then uvkit ID Kit 1024 4 alone. Use an AI image editor (e.g. Nano Banana 3) on base.png with prompt.txt, mask.png and guide.png. Preserve UVs, omit guides and baked light. Save opaque paint.png beside scene. trial paintmap ID paint.png 4 1024;seamcheck ID;require with preview=model. Inspect peak seam and sides before accepting. For repeats see help trim.";
pub(crate) const TRIM_GUIDE: &str = "trim S|@id material row rows [repeat=1 [padding=2]]\nTile horizontally. Equal bands, row 0 at top. @id maps the whole linked family. Use aligned clean/worn sheets. kit H hall;mat clean FFFFFF 0 .6 clean.png;mat worn FFFFFF 0 .7 worn.png;trim @H.b0.left.panel clean 1 2;paint H.b1.left.panel worn";

// The additional cost is per unique mesh, independent of the number of copies.
const TRIANGLE_LIMIT: usize = 262_144;
const SAMPLE_LIMIT: usize = 2_000_000;

fn band_mesh(source: &Mesh, repeat: f32, top: f64, bottom: f64) -> Res<Mesh> {
    let (charts, count) = atlas::islands(source);
    let mut bounds = vec![(DVec2::INFINITY, DVec2::NEG_INFINITY); count];
    // An indexed corner always belongs to only one chart. Avoid applying the
    // transform more than once to vertices shared by neighboring triangles.
    let mut ids = vec![None; source.uvs.len()];
    for (face, chart) in source.indices.as_chunks::<3>().0.iter().zip(charts) {
        let (lo, hi) = &mut bounds[chart];
        for &v in face {
            let uv = Vec2::from(source.uvs[v as usize]).as_dvec2();
            *lo = lo.min(uv);
            *hi = hi.max(uv);
            ids[v as usize] = Some(chart);
        }
    }
    if bounds
        .iter()
        .any(|(lo, hi)| (*hi - *lo).min_element() <= 0.)
    {
        return Err("collapsed UV island, restore the original UVs first".into());
    }
    let mut out = source.clone();
    for (uv, chart) in out.uvs.iter_mut().zip(ids) {
        let Some(index) = chart else { continue };
        let (lo, hi) = bounds[index];
        let q = (Vec2::from(*uv).as_dvec2() - lo) / (hi - lo);
        *uv = [q.x as f32 * repeat, (top + q.y * (bottom - top)) as f32];
    }
    for face in out.indices.as_chunks::<3>().0 {
        let [a, b, c] = face.map(|i| Vec2::from(out.uvs[i as usize]));
        let det = (b - a).perp_dot(c - a);
        if !det.is_finite() || det == 0. {
            return Err("collapsed UV triangle, use a taller band or repair the UVs".into());
        }
    }
    Ok(out)
}

pub(super) fn trim(scene: &mut Scene, args: &[&str]) -> Res<()> {
    let [selector, material, row, rows, opts @ ..] = args else {
        return Err(TRIM_GUIDE.lines().next().unwrap().into());
    };
    if opts.len() > 2 {
        return Err(TRIM_GUIDE.lines().next().unwrap().into());
    }
    scene.mat(material)?;
    let sheet = scene.materials[*material]
        .texture
        .as_ref()
        .ok_or("trim needs a textured material")?;
    let row = row.parse::<u32>().map_err(|_| "expected row index")?;
    let rows = rows.parse::<u32>().map_err(|_| "expected row count")?;
    if row >= rows || !sheet.height.is_multiple_of(rows) {
        return Err("row must be in 0..rows and sheet height divisible by rows".into());
    }
    let repeat = scalar(opts.first().unwrap_or(&"1"))?;
    if !(0.01..=4096.).contains(&repeat) {
        return Err("expected horizontal repeats 0.01..4096".into());
    }
    let padding = opts
        .get(1)
        .unwrap_or(&"2")
        .parse::<u32>()
        .map_err(|_| "expected pixel padding")?;
    let height = sheet.height / rows;
    if padding >= height / 2 {
        return Err("each band needs at least two pixels after padding".into());
    }
    // Inset an extra half texel for linear sampling at the extreme UV values.
    let top = (f64::from(row * height + padding) + 0.5) / f64::from(sheet.height);
    let bottom = (f64::from((row + 1) * height - padding) - 0.5) / f64::from(sheet.height);
    let selected = if let Some(member) = selector.strip_prefix('@') {
        // Match the exact source or one of its links, never a wildcard or a
        // disconnected copy that happens to share the same mesh allocation.
        scene.get(member)?;
        let source = scene.linked.get(member).map_or(member, String::as_str);
        std::iter::once(source)
            .chain(scene.instances(source))
            .map(str::to_owned)
            .collect()
    } else {
        let selected = scene.select(selector)?;
        let names: HashSet<_> = selected.iter().collect();
        for (child, parent) in scene.linked.iter() {
            if names.contains(child) != names.contains(parent) {
                return Err(format!(
                    "trim requires {parent} and linked {child} together. Use @{parent} for the family or unlink first"
                ));
            }
        }
        selected
    };
    // Build replacements first, sharing the result across all selected copies.
    // Positions, indices, pins and sockets stay intact, even on a linked family.
    let mut changed = HashMap::new();
    let mut tris = 0usize;
    for name in &selected {
        let o = &scene.objects[name];
        if let std::collections::hash_map::Entry::Vacant(e) = changed.entry(Arc::as_ptr(&o.mesh)) {
            tris += o.tris();
            if tris > TRIANGLE_LIMIT {
                return Err("trim exceeds 262144 unique triangles, select fewer sources".into());
            }
            let mesh =
                band_mesh(&o.mesh, repeat, top, bottom).map_err(|why| format!("{name}: {why}"))?;
            e.insert(Arc::new(mesh));
        }
    }
    let objects = Arc::make_mut(&mut scene.objects);
    for name in selected {
        let o = objects.get_mut(&name).unwrap();
        o.mesh = changed[&Arc::as_ptr(&o.mesh)].clone();
        o.mat = (*material).to_string();
    }
    scene.prune_generated()
}

struct Edge {
    key: [[u32; 3]; 2],
    vertices: [u32; 3],
    face: usize,
    forward: bool,
}
fn edges(mesh: &Mesh) -> Res<Vec<Edge>> {
    let mut edges = Vec::with_capacity(mesh.indices.len());
    for (face, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let [a, b, c] = tri.map(|i| Vec2::from(mesh.uvs[i as usize]));
        let det = (b - a).perp_dot(c - a);
        if !det.is_finite() || det == 0. {
            return Err("collapsed UV triangle".into());
        }
        let corners = tri.map(|i| surface::key(mesh.positions[i as usize]));
        for i in 0..3 {
            let j = (i + 1) % 3;
            let forward = corners[i] < corners[j];
            let (x, y) = if forward { (i, j) } else { (j, i) };
            edges.push(Edge {
                key: [corners[x], corners[y]],
                vertices: [tri[x], tri[y], tri[(i + 2) % 3]],
                face,
                forward,
            });
        }
    }
    edges.sort_unstable_by_key(|edge| (edge.key, edge.face));
    Ok(edges)
}

struct Peak {
    delta: u8,
    name: String,
    faces: [usize; 2],
    pixels: [[u32; 2]; 2],
}
#[derive(Default)]
struct Scan {
    seams: usize,
    samples: usize,
    total: usize,
    peak: Option<Peak>,
}

// Move towards the opposite corner by at most one texel, remaining inside
// skinny triangles. Sampling exactly on a wrap would hide a discontinuity.
fn sample(
    tex: &Texture,
    tint: Vec3,
    dim: Vec2,
    [a, b, c]: [Vec2; 3],
    t: f32,
) -> ([u8; 3], [u32; 2]) {
    let p = a.lerp(b, t);
    let length = ((c - p) * dim).length();
    let uv = p.lerp(c, 1. / length.max(2.));
    let color = atlas::srgb(tint * view::texture(tex, uv));
    let px = ((uv - uv.floor()) * dim)
        .floor()
        .min(dim - 1.)
        .as_uvec2()
        .to_array();
    (color, px)
}

impl Scan {
    fn inspect(&mut self, name: &str, mesh: &Mesh, material: &Material) -> Res<()> {
        let tex = material
            .texture
            .as_ref()
            .ok_or("no base color texture, select painted objects")?;
        let dim = Vec2::new(tex.width as f32, tex.height as f32);
        let tint = Vec3::from(material.color);
        let edges = edges(mesh)?;
        for pair in edges.chunk_by(|a, b| a.key == b.key) {
            let [a, b] = pair else {
                return Err("cannot compare an open or non-manifold edge".into());
            };
            if a.forward == b.forward {
                return Err("inconsistent face winding".into());
            }
            let side = |e: &Edge| e.vertices.map(|i| Vec2::from(mesh.uvs[i as usize]));
            let (left, right) = (side(a), side(b));
            if left[..2] == right[..2] {
                continue;
            }
            let length = |s: [Vec2; 3]| ((s[0] - s[1]) * dim).length();
            let n = length(left).max(length(right)).ceil().clamp(3., 32.) as usize;
            self.seams += 1;
            self.samples += n;
            if self.samples > SAMPLE_LIMIT {
                return Err("over 2 million seam samples, narrow selection".into());
            }
            for i in 0..n {
                let t = (i as f32 + 0.5) / n as f32;
                let (x, px) = sample(tex, tint, dim, left, t);
                let (y, py) = sample(tex, tint, dim, right, t);
                let delta = x
                    .into_iter()
                    .zip(y)
                    .map(|(p, q)| p.abs_diff(q))
                    .max()
                    .unwrap();
                self.total += usize::from(delta);
                if delta > 0 && self.peak.as_ref().is_none_or(|p| delta > p.delta) {
                    self.peak = Some(Peak {
                        delta,
                        name: name.into(),
                        faces: [a.face, b.face],
                        pixels: [px, py],
                    });
                }
            }
        }
        Ok(())
    }
}

pub(super) fn seamcheck(scene: &Scene, args: &[&str]) -> Res<String> {
    let [selector, opts @ ..] = args else {
        return Err("seamcheck S [max_delta]".into());
    };
    if opts.len() > 1 {
        return Err("seamcheck S [max_delta]".into());
    }
    let tolerance = opts
        .first()
        .map(|v| v.parse::<u8>())
        .transpose()
        .map_err(|_| "expected integer max_delta from 0 to 255")?;
    let mut scan = Scan::default();
    let mut seen = HashSet::new();
    let mut tris = 0;
    for id in scene.select(selector)? {
        let object = &scene.objects[&id];
        if !seen.insert((Arc::as_ptr(&object.mesh), &object.mat)) {
            continue;
        }
        tris += object.tris();
        if tris > TRIANGLE_LIMIT {
            return Err(
                "seamcheck exceeds 262144 unique mesh-material triangles, narrow selection".into(),
            );
        }
        scan.inspect(&id, &object.mesh, &scene.materials[&object.mat])
            .map_err(|why| format!("{id}: {why}"))?;
    }
    if scan.samples == 0 {
        return Err("no paired UV cuts to compare".into());
    }
    let peak = scan.peak.as_ref().map_or(0, |p| p.delta);
    let mut summary = format!(
        "seams={} samples={} peak={} mean={:.2}",
        scan.seams,
        scan.samples,
        peak,
        scan.total as f64 / scan.samples as f64
    );
    if let Some(p) = scan.peak {
        let (labels, _) = atlas::islands(&scene.objects[&p.name].mesh);
        let [i, j] = p.faces.map(|f| labels[f]);
        let [[x, y], [u, v]] = p.pixels;
        summary += &format!(" object={} islands={i},{j} px={x},{y}|{u},{v}", p.name);
    }
    if tolerance.is_some_and(|v| peak > v) {
        return Err(format!(
            "{summary} above tolerance, review the adjoining colors"
        ));
    }
    Ok(summary)
}
