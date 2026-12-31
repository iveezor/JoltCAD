//! Any parts into one closed, evenly built, low-poly skin. The triangle size
//! follows curvature, so the budget goes to faces and paws instead of flanks.
use super::carve::Carve;
use super::lens::Lens;
use super::net::{Guide, Net};
use super::*;
use crate::rays::Tree;
use rayon::prelude::*;

pub(in crate::scene) type Surface = (Vec<Vec3>, Vec<[u32; 3]>);
/// A surface with a cut edge, and which points lie on it.
type Half = (Vec<Vec3>, Vec<[u32; 3]>, Vec<bool>);

pub(super) struct Plan {
    triangles: usize,
    texture: Option<u32>,
    /// Faces that meet at more than this many degrees get a hard edge.
    crease: f32,
    blend: f32,
    symmetry: Option<bool>,
    solid: Option<bool>,
    detail: usize,
    even: f32,
    focus: Lens,
    pub carve: Option<Carve>,
}

pub(super) fn run(s: &mut Scene, selector: &str, target: &str, options: &[&str]) -> Res<()> {
    skin(s, selector, target, options, None)
}
/// A new skin over the parts, with relief worked into it if there is any.
pub(super) fn skin(
    s: &mut Scene,
    selector: &str,
    target: &str,
    options: &[&str],
    carve: Option<Carve>,
) -> Res<()> {
    // Other commands say tris=, res= and new=. They mean the same here.
    let mut target = target.to_owned();
    let mut list: Vec<String> = Vec::with_capacity(options.len());
    for o in [target.clone()]
        .iter()
        .map(String::as_str)
        .chain(options.iter().copied())
    {
        match o.split_once('=') {
            None => target = o.to_owned(),
            Some(("tris" | "triangles", n)) => target = n.to_owned(),
            Some(("new", id)) => list.push(format!("name={id}")),
            Some(("res", n)) => list.push(format!("texture={n}")),
            Some(_) => list.push(o.to_owned()),
        }
    }
    let target = target.as_str();
    let options: Vec<&str> = list.iter().map(String::as_str).collect();
    let mut o = crate::parse::Options::parse(
        &options,
        &[
            "name", "texture", "blend", "symmetry", "solid", "detail", "even", "focus",
        ],
    )?;
    let auto = |v: Option<&str>, on: &str| match v {
        None | Some("auto") => Ok(None),
        Some("off") => Ok(Some(false)),
        Some(x) if x == on => Ok(Some(true)),
        _ => Err(format!("expected auto, {on} or off")),
    };
    let symmetry = match (auto(o.take("symmetry"), "x")?, &carve) {
        // Two halves with the same bark look like a mirror.
        (None, Some(_)) => Some(false),
        (v, _) => v,
    };
    let plan = Plan {
        focus: match o.take("focus") {
            Some(v) => Lens::read(s, v, symmetry == Some(true))?,
            None => Lens::default(),
        },
        triangles: crate::parse::count(target, 60, 100_000, "remesh triangles")?,
        blend: o.number("blend", 0., 100.)?.unwrap_or(0.),
        symmetry,
        solid: auto(o.take("solid"), "on")?,
        detail: o.count("detail", 32, 4000)?.unwrap_or(224).min(400),
        even: o.number("even", 0., 1.)?.unwrap_or(0.),
        // A carved low-poly rock shows its facets.
        crease: if carve.is_some() && s.flat_style() {
            0.
        } else {
            42.
        },
        texture: match o.take("texture") {
            Some("off") => None,
            v => {
                let n = crate::parse::count(v.unwrap_or("1024"), 64, 4096, "texture")?;
                Some(n as u32)
            }
        },
        carve,
    };
    let ids = s.select(selector)?;
    let name = match o.take("name") {
        Some(n) => n.to_owned(),
        None if ids.len() == 1 => ids[0].clone(),
        // The first of a list gives the name.
        None => match (selector.split(',').next().unwrap_or(selector))
            .trim_end_matches(['*', '.', '_', '-'])
        {
            "" => "model".into(),
            n => n.to_owned(),
        },
    };
    id(&name)?;
    if s.objects.contains_key(&name) && !ids.contains(&name) {
        return Err(format!("{name} is another part, choose name=ID"));
    }
    if let Some(bound) = ids.iter().find(|i| s.rig.is_bound(i)) {
        return Err(format!(
            "{bound} is bound to a skeleton, unbind it before remesh"
        ));
    }
    let draws: Vec<Draw> = s.selected(selector)?.into_iter().map(|(_, d)| d).collect();
    let (mesh, base, note) = build(&draws, &plan)?;
    // Copies outside the selection keep their own mesh.
    for copy in s
        .linked
        .iter()
        .filter(|(c, m)| ids.contains(m) && !ids.contains(c))
        .map(|(c, _)| c.clone())
        .collect::<Vec<_>>()
    {
        Arc::make_mut(&mut s.linked).remove(&copy);
    }
    let old = s.objects[&ids[0]].mat.clone();
    let mut rest = ids.clone();
    rest.sort_by_key(|i| !s.linked.contains_key(i));
    for i in &rest {
        s.remove(i)?;
    }
    let mat = match base {
        Some(m) => {
            let mut m = m;
            let id = (1..)
                .map(|i| {
                    if i == 1 {
                        name.clone()
                    } else {
                        format!("{name}.{i}")
                    }
                })
                .find(|n| !s.materials.contains_key(n) || (s.atlas_mats.contains(n)))
                .unwrap();
            m.name = Some(Arc::from(id.as_str()));
            Arc::make_mut(&mut s.materials).insert(id.clone(), m);
            s.atlas_mats.insert(id.clone());
            id
        }
        None => old,
    };
    let pivot = mesh.1;
    let mut grains = crate::scene::coat::grain::Grains::new(&draws);
    grains.shift = pivot;
    s.insert(
        &name,
        Object {
            sockets: Arc::default(),
            mesh: Arc::new(mesh.0),
            mat,
            position: pivot,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        },
    )?;
    let state = Arc::make_mut(&mut s.intake);
    state.grains.insert(name.clone(), Arc::new(grains));
    forget_unused(s);
    s.prune_generated()?;
    s.texture_budget()?;
    say(format!("{name} {note}"));
    Ok(())
}

/// Pictures of an import have no use once their part is rebuilt.
fn forget_unused(s: &mut Scene) {
    let gone: Vec<String> = s
        .intake
        .raw
        .keys()
        .filter(|i| !s.objects.contains_key(*i))
        .cloned()
        .collect();
    if gone.is_empty() {
        return;
    }
    let used: std::collections::HashSet<&String> = s.objects.values().map(|o| &o.mat).collect();
    let stems: Vec<&str> = gone
        .iter()
        .map(|g| g.split('.').next().unwrap_or(g))
        .collect();
    let drop: Vec<String> = s
        .materials
        .iter()
        .filter(|(n, m)| {
            !used.contains(n)
                && m.texture.is_some()
                && stems.contains(&n.split('.').next().unwrap_or(n))
        })
        .map(|(n, _)| n.clone())
        .collect();
    let mats = Arc::make_mut(&mut s.materials);
    for n in &drop {
        mats.remove(n);
    }
    let raw = &mut Arc::make_mut(&mut s.intake).raw;
    for g in gone {
        raw.remove(&g);
    }
}

type Key = [u8; 32];
type Built = ((Mesh, Vec3), Option<Material>, String);
static DONE: Mutex<Vec<(Key, Arc<Built>)>> = Mutex::new(Vec::new());

fn digest(draws: &[Draw], plan: &Plan) -> Key {
    let mut h = ring::digest::Context::new(&ring::digest::SHA256);
    let Plan {
        triangles,
        texture,
        crease,
        blend,
        symmetry,
        solid,
        detail,
        even,
        focus,
        carve,
    } = plan;
    h.update(
        format!(
            "{triangles}{texture:?}{crease}{blend}{symmetry:?}{solid:?}{detail}{even}{focus:?}{carve:?}"
        )
        .as_bytes(),
    );
    for d in draws {
        h.update(bytemuck::cast_slice(&d.matrix.to_cols_array()));
        h.update(bytemuck::cast_slice(&d.mesh.positions));
        h.update(bytemuck::cast_slice(&d.mesh.normals));
        h.update(bytemuck::cast_slice(&d.mesh.uvs));
        h.update(bytemuck::cast_slice(&d.mesh.indices));
        h.update(bytemuck::cast_slice(&d.mat.color));
        h.update(bytemuck::cast_slice(&[d.mat.metallic, d.mat.roughness]));
        if let Some(f) = &d.mat.finish {
            h.update(format!("{:?}{}", f.emission, f.strength).as_bytes());
        }
        for t in d.mat.textures() {
            h.update(&t.rgb);
        }
    }
    h.finish().as_ref().try_into().unwrap()
}

fn build(draws: &[Draw], plan: &Plan) -> Res<Built> {
    let key = digest(draws, plan);
    let known = {
        let done = DONE.lock().unwrap_or_else(|e| e.into_inner());
        done.iter().find(|d| d.0 == key).map(|d| d.1.clone())
    };
    if let Some(b) = known {
        return Ok((*b).clone());
    }
    let b = make(draws, plan)?;
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    if done.len() >= 4 {
        done.remove(0);
    }
    done.push((key, Arc::new(b.clone())));
    Ok(b)
}

fn make(draws: &[Draw], plan: &Plan) -> Res<Built> {
    let total: usize = draws.iter().map(|d| d.mesh.indices.len() / 3).sum();
    if total > 1_000_000 {
        return Err("remesh reads up to 1000000 triangles".into());
    }
    crate::operation::stage("remesh");
    // Through a lens everything up to the finished net happens in the swollen
    // space.
    let originals = draws;
    let swollen = (!plan.focus.is_empty()).then(|| plan.focus.draws(draws));
    let draws = swollen.as_deref().unwrap_or(draws);
    let kept = if plan.solid == Some(true) || plan.blend > 0. || draws.len() > 1 {
        None
    } else {
        mended(&draws[0])
    };
    if kept.is_none() && plan.solid == Some(false) {
        return Err("surface is torn or in several pieces, use solid=auto".into());
    }
    let fused = kept.is_none();
    let (surface, unit) = match kept {
        Some(s) => (s, 0.),
        None => {
            let c = volume::skin(draws, plan.detail, plan.blend)?;
            let mut p = c.p;
            if plan.blend == 0. {
                snap(&mut p, &c.f, draws, c.cell)?;
            }
            ((p, c.f), c.cell)
        }
    };
    let (mut surface, pieces) = largest(surface);
    let mut cut = None;
    if let Some(c) = &plan.carve {
        let tones = c.work(&mut surface, draws)?;
        cut = Some((surface.clone(), tones));
    }
    let dense = (6 * plan.triangles).max(24_000);
    if surface.1.len() > dense * 3 / 2 {
        let mut net = Net::new(surface.0, surface.1);
        net.measure();
        net.relax(0.1);
        net.relax(0.05);
        for step in [4, 2, 1] {
            net.reduce(dense * step, 1e-3)?;
            net.even_out();
            net.relax(0.02);
        }
        let (p, f, _) = net.finish();
        surface = (p, f);
    }
    let (lo, hi) = surface.0.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    );
    let pivot = Vec3::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, lo.z);
    for p in &mut surface.0 {
        *p -= pivot;
    }
    let extent = (hi - lo).max_element();
    let mut whole = [reference(&surface)];
    let tree = Tree::swift(&whole)?;
    let mirrored = match plan.symmetry {
        Some(v) => v.then_some(0.),
        None => {
            let off = lean(&surface.0, &tree, extent);
            (off < 0.0045 * extent).then_some(off)
        }
    };
    let budget = plan.triangles / if mirrored.is_some() { 2 } else { 1 };
    let mut guide = Guide {
        reach: extent * 0.05,
        tree,
    };
    let (mut p, f, rim) = if mirrored.is_some() {
        half(&surface)?
    } else {
        let n = surface.0.len();
        (surface.0.clone(), surface.1.clone(), vec![false; n])
    };
    let area: f32 = f
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| p[i as usize]);
            (b - a).cross(c - a).length() * 0.5
        })
        .sum();
    for (q, _) in p.iter_mut().zip(&rim).filter(|(_, r)| **r) {
        q.x = 0.;
    }
    let mut net = Net::new(p, f);
    net.rim = rim;
    net.free_rim();
    // Coarse sources need points to work with first.
    if net.live < 5 * budget {
        net.split_long(1.5 * (area / (0.433 * 5. * budget as f32)).sqrt());
    }
    net.measure();
    let even = 0.003 * 40f64.powf(plan.even as f64);
    for step in [2.6, 1.8, 1.35, 1.12, 1.] {
        crate::operation::checkpoint()?;
        net.reduce((budget as f32 * step) as usize, even)?;
        net.even_out();
        net.follow(&guide);
        net.relax(0.02);
        net.relax(0.02);
    }
    net.follow(&guide);
    net.relax(0.01);
    net.part();
    let (p, f, rim) = net.finish();
    let (p, f) = if mirrored.is_some() {
        mirror(p, f, &rim, extent * 2e-4)
    } else {
        (p, f)
    };
    let (mut p, mut pivot, mut extent) = (p, pivot, extent);
    if !plan.focus.is_empty() {
        let real = |p: &[Vec3]| -> Vec<Vec3> {
            p.par_iter().map(|p| plan.focus.back(*p + pivot)).collect()
        };
        (p, surface.0) = (real(&p), real(&surface.0));
        let lo = p.iter().copied().reduce(Vec3::min).unwrap_or_default();
        let hi = p.iter().copied().reduce(Vec3::max).unwrap_or_default();
        pivot = ((lo + hi) * 0.5).with_z(lo.z);
        extent = (hi - lo).max_element();
        for p in p.iter_mut().chain(&mut surface.0) {
            *p -= pivot;
        }
        whole = [reference(&surface)];
        guide = Guide {
            reach: extent * 0.05,
            tree: Tree::swift(&whole)?,
        };
    }
    let mesh = shaded(&p, &f);
    let audit = surface::audit(&mesh);
    if audit[0] + audit[1] != 0 {
        return Err(format!(
            "remesh left {} open edges and {} flat triangles, try another budget or solid=on",
            audit[0], audit[1]
        ));
    }
    let off = drift(&mesh, &guide);
    let mut out = Draw {
        mesh: Arc::new(mesh),
        matrix: Mat4::from_translation(pivot),
        mat: Material::default(),
    };
    let faces = out.mesh.indices.len() / 3;
    let mut note = format!(
        "remeshed {total} to {faces} triangles, off by {:.2} mm average, {:.2} mm at most",
        off.0 * 1e3,
        off.1 * 1e3
    );
    if mirrored.is_some() {
        note += ", mirrored across x";
    }
    if fused {
        note += &format!(", fused at {:.1} mm", unit * 1e3);
    }
    if pieces > 1 {
        note += &format!(", {pieces} pieces that do not touch");
    }
    let material = match plan.texture {
        Some(size) => {
            crate::operation::stage("bake");
            let fine;
            let form = if let Some((mut full, tones)) = cut {
                full.0.iter_mut().for_each(|p| *p -= pivot);
                let draw = [reference(&full)];
                fine = (Tree::swift(&draw)?, draw, tones);
                Some((&fine.1[0], &fine.0, Some(&fine.2[..])))
            } else {
                (plan.blend > 0.).then_some((&whole[0], &guide.tree, None))
            };
            let (mesh, mat, told) = bake::transfer(&out, originals, form, size, extent)?;
            out.mesh = Arc::new(mesh);
            note += &told;
            Some(mat)
        }
        None => {
            out.mesh = Arc::new(surface::shade(&out.mesh, plan.crease)?);
            None
        }
    };
    let mesh = Arc::unwrap_or_clone(out.mesh);
    Ok(((mesh, pivot), material, note))
}

/// A single surface that only needs small repairs, or nothing when a new
/// skin around it is the better answer.
fn mended(d: &Draw) -> Option<Surface> {
    let r = shell::inspect(&d.mesh);
    let p: Vec<Vec3> = r
        .points
        .iter()
        .map(|&p| d.matrix.transform_point3(p))
        .collect();
    let mut area = vec![0f32; r.shells];
    let mut faces: Vec<([u32; 3], u32)> = d
        .mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .zip(&r.of)
        .map(|(t, &k)| (t.map(|i| r.weld[i as usize]), k))
        .collect();
    for (t, k) in &faces {
        let [a, b, c] = t.map(|i| p[i as usize]);
        area[*k as usize] += (b - a).cross(c - a).length();
    }
    let total: f32 = area.iter().sum();
    let main = (0..r.shells).max_by(|&a, &b| area[a].total_cmp(&area[b]))?;
    // Crumbs go, but a second real piece means the parts must be fused.
    if area[main] < 0.97 * total || r.open + r.tangled > r.of.len() / 40 {
        return None;
    }
    faces.retain(|(_, k)| *k as usize == main);
    let mut f: Vec<[u32; 3]> = faces.into_iter().map(|(t, _)| t).collect();
    if d.matrix.determinant() < 0. {
        f.iter_mut().for_each(|t| t.swap(1, 2));
    }
    let mut p = p;
    for _ in 0..6 {
        let mut edges = HashMap::<(u32, u32), Vec<u32>>::with_capacity(f.len() * 3 / 2);
        for (i, t) in f.iter().enumerate() {
            for k in 0..3 {
                edges
                    .entry((t[k], t[(k + 1) % 3]))
                    .or_default()
                    .push(i as u32);
            }
        }
        let mut bad = vec![false; f.len()];
        for list in edges.values().filter(|l| l.len() > 1) {
            list.iter().for_each(|&i| bad[i as usize] = true);
        }
        if bad.iter().any(|&b| b) {
            let mut k = 0;
            f.retain(|_| {
                k += 1;
                !bad[k - 1]
            });
            continue;
        }
        fans(&mut p, &mut f);
        let loops = rims(&f)?;
        if loops.is_empty() {
            let base = p[f.first()?[0] as usize];
            let volume: f32 = f
                .iter()
                .map(|t| {
                    let [a, b, c] = t.map(|i| p[i as usize] - base);
                    a.dot(b.cross(c))
                })
                .sum();
            if volume < 0. {
                f.iter_mut().for_each(|t| t.swap(1, 2));
            }
            return Some((p, f));
        }
        for l in loops {
            if l.len() > 400 {
                return None;
            }
            if l.len() == 3 {
                f.push([l[0], l[2], l[1]]);
                continue;
            }
            let middle = l.iter().map(|&i| p[i as usize]).sum::<Vec3>() / l.len() as f32;
            let c = p.len() as u32;
            p.push(middle);
            for k in 0..l.len() {
                f.push([l[(k + 1) % l.len()], l[k], c]);
            }
        }
    }
    None
}

/// Give every separate fan of triangles its own point.
fn fans(p: &mut Vec<Vec3>, f: &mut [[u32; 3]]) {
    let mut ring = vec![Vec::new(); p.len()];
    for (i, t) in f.iter().enumerate() {
        for &v in t {
            ring[v as usize].push(i);
        }
    }
    for (v, faces) in ring.iter().enumerate() {
        let v = v as u32;
        let mut left = faces.clone();
        let mut first = true;
        while let Some(seed) = left.pop() {
            let mut group = vec![seed];
            let mut k = 0;
            while k < group.len() {
                let t = f[group[k]];
                k += 1;
                left.retain(|&other| {
                    let touch = f[other]
                        .iter()
                        .any(|x| *x != v && t.contains(x) && *x != u32::MAX);
                    if touch {
                        group.push(other);
                    }
                    !touch
                });
            }
            if !first {
                let copy = p.len() as u32;
                p.push(p[v as usize]);
                for g in group {
                    for x in &mut f[g] {
                        if *x == v {
                            *x = copy;
                        }
                    }
                }
            }
            first = false;
        }
    }
}

/// Closed loops of edges with one face, in face direction.
fn rims(f: &[[u32; 3]]) -> Option<Vec<Vec<u32>>> {
    let mut edges = std::collections::HashSet::with_capacity(f.len() * 3);
    for t in f {
        for k in 0..3 {
            edges.insert((t[k], t[(k + 1) % 3]));
        }
    }
    let mut next = BTreeMap::new();
    for &(a, b) in &edges {
        if !edges.contains(&(b, a)) && next.insert(a, b).is_some() {
            return None;
        }
    }
    let mut out = vec![];
    while let Some((&start, _)) = next.first_key_value() {
        let mut l = vec![start];
        let mut at = next.remove(&start)?;
        while at != start {
            l.push(at);
            at = next.remove(&at)?;
        }
        if l.len() < 3 {
            return None;
        }
        out.push(l);
    }
    Some(out)
}

/// Normals of all points, weighted by area.
fn normals(p: &[Vec3], f: &[[u32; 3]]) -> Vec<Vec3> {
    let mut n = vec![Vec3::ZERO; p.len()];
    for t in f {
        let [a, b, c] = t.map(|i| p[i as usize]);
        let area = (b - a).cross(c - a);
        t.iter().for_each(|&i| n[i as usize] += area);
    }
    n.par_iter_mut().for_each(|n| *n = n.normalize_or_zero());
    n
}

/// Slide points along the surface to the middle of their neighbors, so that
/// narrow triangles open up.
fn comb(p: &mut [Vec3], f: &[[u32; 3]], passes: usize) {
    for _ in 0..passes {
        let n = normals(p, f);
        let mut sum = vec![(Vec3::ZERO, 0f32); p.len()];
        for t in f {
            let q = t.map(|i| p[i as usize]);
            for k in 0..3 {
                let s = &mut sum[t[k] as usize];
                s.0 += q[(k + 1) % 3] + q[(k + 2) % 3];
                s.1 += 2.;
            }
        }
        p.par_iter_mut().zip(sum).zip(n).for_each(|((p, s), n)| {
            let way = s.0 / s.1.max(1.) - *p;
            *p += 0.7 * (way - n * way.dot(n));
        });
    }
}

/// Contour points float a little above the surface. Lower them along their
/// normals by a depth that changes gently, so triangles do not fold.
fn snap(p: &mut [Vec3], f: &[[u32; 3]], draws: &[Draw], cell: f32) -> Res<()> {
    let tree = Tree::swift(draws)?;
    comb(p, f, 4);
    for (reach, passes) in [(1.3, 3), (0.5, 1)] {
        let n = normals(p, f);
        let mut depth: Vec<(f32, Vec3)> = p
            .par_iter()
            .zip(n)
            .map(|(p, n)| {
                let d = tree
                    .nearest(*p, Some(n), reach * cell)
                    .map_or(0., |h| 0.94 * (h.point - *p).dot(n));
                (d, n)
            })
            .collect();
        for _ in 0..passes {
            let mut sum = vec![(0f32, 0f32); p.len()];
            for t in f {
                let total = t.iter().map(|&i| depth[i as usize].0).sum::<f32>();
                for &i in t {
                    sum[i as usize].0 += total;
                    sum[i as usize].1 += 3.;
                }
            }
            for (d, s) in depth.iter_mut().zip(sum) {
                d.0 = s.0 / s.1.max(1.);
            }
        }
        p.par_iter_mut()
            .zip(depth)
            .for_each(|(p, (d, n))| *p += n * d);
        comb(p, f, 2);
    }
    Ok(())
}

/// Drop floating crumbs, keep every piece of real size.
/// One closed skin around everything.
pub(in crate::scene) fn fused(draws: &[Draw], detail: usize) -> Res<Surface> {
    let c = volume::skin(draws, detail, 0.)?;
    let mut p = c.p;
    snap(&mut p, &c.f, draws, c.cell)?;
    Ok((p, c.f))
}
fn largest((p, f): Surface) -> (Surface, usize) {
    let mut parent: Vec<u32> = (0..p.len() as u32).collect();
    for t in &f {
        for k in 1..3 {
            let (a, b) = (
                shell::find(&mut parent, t[0]),
                shell::find(&mut parent, t[k]),
            );
            parent[a.max(b) as usize] = a.min(b);
        }
    }
    let mut area = HashMap::<u32, f32>::new();
    let roots: Vec<u32> = f.iter().map(|t| shell::find(&mut parent, t[0])).collect();
    for (t, r) in f.iter().zip(&roots) {
        let [a, b, c] = t.map(|i| p[i as usize]);
        *area.entry(*r).or_default() += (b - a).cross(c - a).length();
    }
    let top = area.values().copied().fold(0f32, f32::max);
    let pieces = area.values().filter(|&&a| a > 0.004 * top).count();
    let mut slot = vec![u32::MAX; p.len()];
    let mut q = vec![];
    let f = f
        .iter()
        .zip(roots)
        .filter(|(_, r)| area[r] > 0.004 * top)
        .map(|(t, _)| {
            t.map(|v| {
                if slot[v as usize] == u32::MAX {
                    slot[v as usize] = q.len() as u32;
                    q.push(p[v as usize]);
                }
                slot[v as usize]
            })
        })
        .collect();
    ((q, f), pieces)
}

fn reference((p, f): &Surface) -> Draw {
    Draw {
        mesh: Arc::new(shaded(p, f)),
        matrix: Mat4::IDENTITY,
        mat: Material::default(),
    }
}

/// Smooth normals, weighted by the corner angle.
pub(in crate::scene) fn shaded(p: &[Vec3], f: &[[u32; 3]]) -> Mesh {
    let mut n = vec![Vec3::ZERO; p.len()];
    for t in f {
        let q = t.map(|i| p[i as usize]);
        let face = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or_zero();
        for k in 0..3 {
            let (a, b) = (q[(k + 1) % 3] - q[k], q[(k + 2) % 3] - q[k]);
            n[t[k] as usize] += face * a.cross(b).length().atan2(a.dot(b));
        }
    }
    Mesh {
        positions: p.iter().map(|p| p.to_array()).collect(),
        normals: n
            .iter()
            .map(|n| n.normalize_or(Vec3::Z).to_array())
            .collect(),
        uvs: p
            .iter()
            .map(|p| [p.x + p.y * 0.37, p.z + p.y * 0.61])
            .collect(),
        indices: f.iter().flatten().copied().collect(),
    }
}

/// How far the left half is from the right half, for the worst 3 %. One small
/// thing on one side, like a tail that bends, counts from 2 % of the size.
fn lean(p: &[Vec3], tree: &Tree, extent: f32) -> f32 {
    let step = (p.len() / 3000).max(1);
    let mut off: Vec<f32> = p
        .par_iter()
        .step_by(step)
        .map(|&v| {
            tree.nearest(Vec3::new(-v.x, v.y, v.z), None, extent)
                .map_or(extent, |h| h.distance)
        })
        .collect();
    off.sort_unstable_by(f32::total_cmp);
    let most = off[(off.len() * 97 / 100).min(off.len() - 1)];
    most.max(off[off.len() - 1] * 0.225)
}

/// The +X side of a surface, cut along the plane.
fn half((p, f): &Surface) -> Res<Half> {
    let extent = p.iter().map(|p| p.x.abs()).fold(0f32, f32::max);
    let eps = extent * 1e-5;
    let mut p: Vec<Vec3> = p.clone();
    for q in &mut p {
        if q.x.abs() < eps {
            q.x = 0.;
        }
    }
    let mut cut = HashMap::<(u32, u32), u32>::new();
    let mut out = vec![];
    for t in f {
        let side = t.map(|i| p[i as usize].x);
        if side.iter().all(|&x| x <= 0.) {
            continue;
        }
        if side.iter().all(|&x| x >= 0.) {
            out.push(*t);
            continue;
        }
        let mut ring = vec![];
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (x, y) = (side[k], side[(k + 1) % 3]);
            if x >= 0. {
                ring.push(a);
            }
            if (x > 0. && y < 0.) || (x < 0. && y > 0.) {
                let key = (a.min(b), a.max(b));
                let m = *cut.entry(key).or_insert_with(|| {
                    let (u, v) = (p[key.0 as usize], p[key.1 as usize]);
                    let mut q = u.lerp(v, u.x / (u.x - v.x));
                    q.x = 0.;
                    p.push(q);
                    p.len() as u32 - 1
                });
                ring.push(m);
            }
        }
        for k in 1..ring.len() - 1 {
            out.push([ring[0], ring[k], ring[k + 1]]);
        }
    }
    if out.is_empty() {
        return Err("nothing on the +x side to mirror".into());
    }
    fans(&mut p, &mut out);
    let mut slot = vec![u32::MAX; p.len()];
    let mut q = vec![];
    for t in &mut out {
        for v in t {
            if slot[*v as usize] == u32::MAX {
                slot[*v as usize] = q.len() as u32;
                q.push(p[*v as usize]);
            }
            *v = slot[*v as usize];
        }
    }
    let mut rim = vec![false; q.len()];
    for l in rims(&out).ok_or("mirror plane cuts the surface badly, use symmetry=off")? {
        for v in l {
            if q[v as usize].x > extent * 1e-3 {
                return Err("surface is open away from the mirror plane, use solid=on".into());
            }
            rim[v as usize] = true;
        }
    }
    Ok((q, out, rim))
}

fn mirror(mut p: Vec<Vec3>, mut f: Vec<[u32; 3]>, rim: &[bool], least: f32) -> Surface {
    let n = p.len();
    let mut twin = Vec::with_capacity(n);
    for i in 0..n {
        if rim[i] {
            p[i].x = 0.;
            twin.push(i as u32);
        } else {
            // A free point on the plane would meet its own twin.
            p[i].x = p[i].x.max(least);
            twin.push(p.len() as u32);
            p.push(p[i] * Vec3::new(-1., 1., 1.));
        }
    }
    for i in 0..f.len() {
        let [a, b, c] = f[i].map(|v| twin[v as usize]);
        f.push([a, c, b]);
    }
    (p, f)
}

/// Mean and largest distance of the new surface from the old one.
fn drift(m: &Mesh, guide: &Guide) -> (f32, f32) {
    let faces = m.indices.as_chunks::<3>().0;
    let d: Vec<f32> = faces
        .par_iter()
        .map(|t| {
            let c = t
                .iter()
                .map(|&i| Vec3::from(m.positions[i as usize]))
                .sum::<Vec3>()
                / 3.;
            guide
                .tree
                .nearest(c, None, f32::INFINITY)
                .map_or(0., |h| h.distance)
        })
        .collect();
    (
        d.iter().sum::<f32>() / d.len().max(1) as f32,
        d.iter().copied().fold(0f32, f32::max),
    )
}
