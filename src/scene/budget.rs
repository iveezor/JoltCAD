//! A model inside a limit of triangles, whatever it is made of. Every part
//! offers coarser versions of itself, a flat picture of itself, or to live on
//! in the picture of the part it sits on. The triangles go where they are
//! seen, and the limit is never missed.
use super::*;
use crate::rays::Tree;
use crate::{Texture, parse::Options};
use glam::{Mat3, Vec2, vec2};
use rayon::prelude::*;

mod card;
mod leaf;
pub(super) mod melt;
mod paint;
mod turn;
use card::Sheet;
use melt::Surface;

pub(super) const HELP: &str =
    "budget S triangles [texture=1024|off] [sheet=needed|all] [cards=on|off] [focus=PART*:3]
card S [axis=auto|x|y|z] [sides=1|2] [texture=256] [name=ID]";

pub(super) const GUIDE: &str = "\
budget S 5000 brings all of S to at most 5000 triangles, always. Build the detailed model first, then call it once, last, on everything: budget * 5000. It keeps names, joints and clips. Triangles go where they are seen: outlines first, hidden and tiny parts last. Spokes, chains, grilles and railings become flat see-through pictures when that looks better than coarse geometry, and small parts on a surface move into its picture.
focus=head*:4 gives a part more. sheet=all puts every part on one picture, and flat see-through ones on a second: one image to repaint with an image generator, one material in the engine. texture=128 for a PS1 look, with style psx. texture=off keeps materials plain, card pictures too go away.
Usual limits: PS1 300-800 a hero prop, 500-1500 a vehicle. Low poly mobile 1500-5000. Game ready 8000-20000 (Roblox: 20000 for each mesh). Hero close-up 50000 up.
card S makes the flat picture by hand, for example card wheel.spokes* sides=2. A chain or a fence seen from the side takes 6 triangles.
End with require 5000: it fails the batch if anything went over.";

pub(super) fn query(_: &Scene, _: &[&str]) -> Res<Option<String>> {
    Ok(None)
}
pub(super) fn edit(s: &mut Scene, fields: &[&str], _: &Path) -> Res<bool> {
    match fields {
        ["budget", name, limit, opts @ ..] => budget(s, name, limit, opts)?,
        ["card", name, opts @ ..] => by_hand(s, name, opts)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// What becomes of a part.
#[derive(Clone)]
enum Way {
    Same,
    /// In world space.
    Shape(Surface),
    /// Its own mesh with fewer triangles, in its own space, pictures kept.
    Own(Arc<Mesh>),
    Card(Sheet, usize),
    /// Lives on in the picture of another part, so far above it.
    Into(usize, f32),
    Gone,
}
#[derive(Clone)]
struct Level {
    tris: usize,
    /// Visible area that is wrong.
    error: f32,
    way: Way,
}
/// Parts that share a mesh.
struct Unit {
    /// The first one owns the mesh.
    ids: Vec<String>,
    draw: Draw,
    tris: usize,
    samples: Vec<Sample>,
    /// Visible area of all copies.
    area: f32,
    size: f32,
    /// Another unit of the same shape, moved or mirrored, and how.
    like: Option<(usize, Mat4)>,
    /// Glass or a light.
    clear: bool,
    /// Glass.
    glass: bool,
    /// Leaves, fur or scales.
    loose: bool,
    /// The full shape.
    old: Option<Arc<Tree>>,
    levels: Vec<Level>,
}
/// Parts that lie on each other over most of their surface, such as the
/// tread and the walls of a tire. They may share one skin.
struct Cluster {
    units: Vec<usize>,
    levels: Vec<Level>,
}
#[derive(Clone, Copy)]
struct Sample {
    p: Vec3,
    n: Vec3,
    /// Half the thickness of the shell it lies on.
    deep: f32,
    /// Area it stands for, times how much of it is seen.
    w: f32,
}

fn see_through(f: &crate::Finish) -> bool {
    f.opacity < 1. || f.transmission > 0. || f.alpha == crate::Alpha::Blend
}
fn welded(d: &Draw) -> (Surface, Vec<u32>, usize) {
    let r = intake::shell::inspect(&d.mesh);
    let p: Vec<Vec3> = (r.points.iter())
        .map(|&p| d.matrix.transform_point3(p))
        .collect();
    let flip = d.matrix.determinant() < 0.;
    let (mut f, mut of) = (vec![], vec![]);
    for (t, &k) in d.mesh.indices.as_chunks::<3>().0.iter().zip(&r.of) {
        let mut t = t.map(|i| r.weld[i as usize]);
        if t[0] == t[1] || t[1] == t[2] || t[2] == t[0] {
            continue;
        }
        if flip {
            t.swap(1, 2);
        }
        f.push(t);
        of.push(k);
    }
    ((p, f), of, r.shells)
}
/// Points spread evenly over the area, the same ones every time.
fn samples((p, f): &Surface, of: &[u32], shells: usize, count: usize) -> Vec<Sample> {
    let mut size = vec![(0f32, 0f32, None::<Vec3>); shells];
    let mut far = Vec::with_capacity(f.len());
    let mut total = 0f32;
    for (t, &k) in f.iter().zip(of) {
        let [a, b, c] = t.map(|i| p[i as usize]);
        let s = &mut size[k as usize];
        let o = *s.2.get_or_insert(a);
        let area = (b - a).cross(c - a).length() / 2.;
        s.0 += area;
        s.1 += (a - o).dot((b - o).cross(c - o)) / 6.;
        total += area;
        far.push(total);
    }
    if total <= 0. {
        return vec![];
    }
    let mut j = 0;
    (0..count)
        .map(|i| {
            let at = total * (i as f32 + 0.5) / count as f32;
            while j + 1 < far.len() && far[j] < at {
                j += 1;
            }
            let [a, b, c] = f[j].map(|i| p[i as usize]);
            let u = (i as f32 * 0.754_877_7).fract();
            let v = (i as f32 * 0.569_840_3).fract();
            let (u, v) = if u + v > 1. { (1. - u, 1. - v) } else { (u, v) };
            let s = size[of[j] as usize];
            Sample {
                p: a + (b - a) * u + (c - a) * v,
                n: (b - a).cross(c - a).normalize_or(Vec3::Z),
                deep: (2. * s.1.abs() / s.0.max(1e-20)).max(0.05 * s.0.sqrt()),
                w: total / count as f32,
            }
        })
        .collect()
}
fn plain(p: &Surface) -> Mesh {
    intake::shaded(&p.0, &p.1)
}
fn place(mesh: Mesh) -> Draw {
    Draw {
        mesh: Arc::new(mesh),
        matrix: Mat4::IDENTITY,
        mat: Material::default(),
    }
}
impl Unit {
    /// Share of the visible area that a shape gets wrong.
    fn miss(&self, now: &Draw) -> f32 {
        let one = std::slice::from_ref(now);
        let Ok(tree) = Tree::swift(one) else {
            return 1.;
        };
        let all: f32 = self.samples.iter().map(|s| s.w).sum();
        let mut bad = 0.;
        for s in &self.samples {
            let near = tree.nearest(s.p, Some(s.n), 3. * s.deep);
            let near = near.or_else(|| tree.nearest(s.p, None, 3. * s.deep));
            let k = near.map_or(1., |h| {
                let bend = (1. - h.flat.dot(s.n)).clamp(0., 1.);
                (h.distance / s.deep).min(1.).max(0.12 * bend)
            });
            bad += k * s.w;
        }
        let missing = bad / all.max(1e-20);
        // Corners that stick out, and holes that got filled.
        let (Some(old), (surface, _, _)) = (&self.old, welded(now)) else {
            return missing;
        };
        let whole: f32 = self.samples.iter().map(|s| s.deep * s.w).sum();
        let deep = whole / all.max(1e-20);
        let spots = samples(&surface, &vec![0; surface.1.len()], 1, 96);
        let bad: f32 = (spots.iter())
            .map(|s| {
                let near = old.nearest(s.p, None, 3. * deep);
                near.map_or(1., |h| (h.distance / deep).min(1.))
            })
            .sum();
        missing + 0.5 * bad / spots.len().max(1) as f32
    }
    /// Coarser shapes of one surface.
    fn shapes(&self, from: &Surface, most: usize, extra: f32, out: &mut Vec<Level>) -> Res<()> {
        let n = from.1.len();
        let mut stops = vec![];
        let mut k = n as f32 * 0.8;
        while k >= 4. {
            if k as usize <= most {
                stops.push(k as usize);
            }
            k *= 0.76;
        }
        self.rate(melt::melt(from, &stops)?, extra, out);
        Ok(())
    }
    fn rate(&self, shapes: Vec<Surface>, extra: f32, out: &mut Vec<Level>) {
        for shape in shapes {
            let tris = shape.1.len();
            if tris < 4 || out.last().is_some_and(|l| l.tris == tris) {
                continue;
            }
            let mesh = plain(&shape);
            let sound = crate::surface::audit(&mesh);
            if sound[1] > 0 {
                continue;
            }
            let spike = if tris < 8 { 0.4 } else { 0. };
            let error = self.miss(&place(mesh)) + extra + spike;
            out.push(Level {
                tris,
                error,
                way: Way::Shape(shape),
            });
        }
    }
    /// Round parts keep evenly divided shapes. The eye forgives few corners
    /// on a wheel, but not a lopsided one.
    fn even(&self, round: Vec<(Surface, f32)>, extra: f32, all: &mut Vec<Level>) {
        let mut own = vec![];
        for (shape, corners) in round {
            self.rate(vec![shape], extra + corners, &mut own);
        }
        if own.iter().any(|l| l.error < 0.35) {
            let most = own.iter().map(|l| l.tris).max().unwrap_or(0);
            for l in all
                .iter_mut()
                .filter(|l| 4 * l.tris <= 5 * most && !matches!(l.way, Way::Same))
            {
                l.error = 2. * l.error + 0.2;
            }
        }
        all.extend(own);
    }
    fn offer(&mut self, most: usize, cards: bool, bake: bool) -> Res<()> {
        let (surface, _, shells) = welded(&self.draw);
        let mut all = vec![Level {
            tris: self.tris,
            error: 0.,
            way: Way::Same,
        }];
        let pictured = self.draw.mat.textures().next().is_some();
        let leaves = self.loose;
        let holed = self
            .draw
            .mat
            .finish
            .as_ref()
            .is_some_and(|f| f.cutout.is_some());
        if pictured || leaves {
            // The same surface keeps its own picture, which is sharper.
            let crown = leaves.then(|| leaf::Crown::new(&self.draw));
            let mut share = (most as f32 / self.tris as f32).min(0.9);
            while share > 0.012 {
                let goal = (self.tris as f32 * share) as usize;
                share *= if leaves { 0.85 } else { 0.72 };
                let mesh = if let Some(crown) = &crown {
                    if goal < 12 {
                        break;
                    }
                    Arc::new(crown.at(goal))
                } else if holed {
                    ship::level::coarser(&self.draw.mesh, goal as f32 / self.tris as f32)
                } else {
                    match crate::optimize::thinned(&self.draw.mesh, goal.max(4), false) {
                        Ok(m) => Arc::new(m),
                        Err(_) => break,
                    }
                };
                let tris = mesh.indices.len() / 3;
                if tris > all.last().map_or(0, |l| l.tris) * 24 / 25 || tris == 0 {
                    continue;
                }
                let now = Draw {
                    mesh: mesh.clone(),
                    ..self.draw.clone()
                };
                all.push(Level {
                    tris,
                    error: self.miss(&now),
                    way: Way::Own(mesh),
                });
            }
        }
        if !holed && !leaves && (bake || !pictured) && !(pictured && self.clear) {
            self.shapes(&surface, most, if pictured { 0.02 } else { 0. }, &mut all)?;
            // One skin around many pieces.
            let least = 80;
            if bake && !self.clear && shells > 1 && surface.0.len() > least && self.tris < 200_000 {
                let d = [self.draw.clone()];
                if let Ok(skin) = intake::fused(&d, 72) {
                    self.shapes(&skin, most.min(1500), 0.05, &mut all)?;
                }
            }
            if surface.0.len() > 12 {
                let one = std::slice::from_ref(&surface);
                let round = turn::turned(one, &self.samples, most.min(self.tris));
                self.even(round, if pictured { 0.02 } else { 0. }, &mut all);
            }
        }
        if cards && !self.clear && !holed && self.tris >= 48 {
            all.extend(flat(&[surface], shells, &self.samples));
        }
        if self.glass {
            // Gaps around a window are easy to see.
            let rough = all.iter_mut().filter(|l| matches!(l.way, Way::Shape(_)));
            rough.for_each(|l| l.error *= 2.);
        }
        self.levels = all;
        Ok(())
    }
}
/// What a flat picture loses to those who look along it: a band around a body
/// faces the wrong way, and things flat on the ground are seen from the side.
fn edge_on(sheet: &Sheet, samples: &[Sample]) -> f32 {
    let out = sheet.axes.z_axis;
    let (all, faces) = samples.iter().fold((0f32, 0f32), |a, s| {
        (a.0 + s.w, a.1 + s.w * s.n.dot(out).abs())
    });
    3. * (0.5 - faces / all.max(1e-20)).max(0.) + 0.6 * out.z.powi(4)
}
/// Flat pictures for something thin and full of gaps.
fn flat(all: &[Surface], shells: usize, samples: &[Sample]) -> Vec<Level> {
    let points: Vec<_> = samples.iter().map(|s| (s.p, s.w)).collect();
    let corners: Vec<Vec3> = all.iter().flat_map(|a| a.0.iter().copied()).collect();
    let sheet = Sheet::fit(&points, &corners, None).facing(samples);
    let wide = sheet.half.min_element() * 2.;
    let turn = sheet.axes.transpose();
    let solid: f32 = (all.iter())
        .flat_map(|(p, f)| {
            f.iter()
                .map(move |t| t.map(|i| (turn * p[i as usize]).truncate()))
        })
        .map(|[a, b, c]| (b - a).perp_dot(c - a).abs() / 4.)
        .sum();
    let solid = solid / (sheet.half.x * sheet.half.y * 4.);
    let slim = sheet.deep / wide.max(1e-9);
    // One rod is cheaper as a rod.
    let rod = wide < 0.12 * sheet.half.max_element();
    if slim >= 0.4 || rod || (shells <= 3 && solid >= 0.4) {
        return vec![];
    }
    // A whole wheel on one picture is a last resort.
    let full = if solid >= 0.4 { 0.25 } else { 0. };
    let edge = edge_on(&sheet, samples) + full;
    let level = |(sides, error)| Level {
        tris: sheet.mesh(&corners, sides).indices.len() / 3,
        error: error + edge,
        way: Way::Card(sheet.clone(), sides),
    };
    [(1, 0.10 + 1.1 * slim), (2, 0.08 + 0.8 * slim)]
        .map(level)
        .into()
}
/// The same shape somewhere else: moved, or seen in a mirror.
fn alike(a: &Unit, b: &Unit) -> Option<Mat4> {
    if a.tris != b.tris || a.draw.mesh.positions.len() != b.draw.mesh.positions.len() {
        return None;
    }
    let ((a0, a1), (b0, b1)) = (a.draw.world_bounds()?, b.draw.world_bounds()?);
    let size = (a1 - a0).max_element();
    if (a1 - a0).distance(b1 - b0) > 1e-3 * size {
        return None;
    }
    let one = std::slice::from_ref(&b.draw);
    let tree = Tree::swift(one).ok()?;
    let (am, bm) = ((a0 + a1) / 2., (b0 + b1) / 2.);
    [1f32, -1.].into_iter().find_map(|x| {
        let m = Mat4::from_translation(bm)
            * Mat4::from_scale(Vec3::new(x, 1., 1.))
            * Mat4::from_translation(-am);
        let same = a.samples.iter().step_by(4).all(|s| {
            let q = m.transform_point3(s.p);
            tree.nearest(q, None, 2e-3 * size).is_some()
        });
        same.then_some(m)
    })
}
fn through(m: Mat4, way: &Way) -> Way {
    let flip = m.determinant() < 0.;
    match way {
        Way::Shape((p, f)) => {
            let p = p.iter().map(|&p| m.transform_point3(p)).collect();
            let f = f.iter().map(|t| if flip { [t[0], t[2], t[1]] } else { *t });
            Way::Shape((p, f.collect()))
        }
        w => w.clone(),
    }
}

fn budget(s: &mut Scene, name: &str, limit: &str, opts: &[&str]) -> Res<()> {
    let limit = limit.strip_prefix("tris=").unwrap_or(limit);
    let limit = crate::parse::count(limit, 4, MAX_TRIS, "budget triangles")?;
    let mut o = Options::parse(opts, &["texture", "sheet", "cards", "focus"])?;
    let size = match o.take("texture") {
        Some("off") => None,
        v => Some(crate::parse::count(v.unwrap_or("1024"), 64, 4096, "texture")? as u32),
    };
    let one = match o.take("sheet") {
        None | Some("needed") => false,
        Some("all") => true,
        _ => return Err("sheet=needed|all".into()),
    };
    let cards = o.toggle("cards")?.unwrap_or(true) && size.is_some();
    let mut focus = vec![];
    for f in o
        .take("focus")
        .unwrap_or_default()
        .split(',')
        .filter(|f| !f.is_empty())
    {
        let (sel, k) = f.rsplit_once(':').unwrap_or((f, "3"));
        let k = crate::parse::bounded(k, 0.01, 100., "focus weight")?;
        focus.extend(s.select(sel)?.into_iter().map(|id| (id, k)));
    }
    let ids = s.select(name)?;
    let before: usize = ids.iter().map(|id| s.objects[id].tris()).sum();
    if before <= limit && !one {
        say(format!("{before} triangles already fit {limit}"));
        return Ok(());
    }
    crate::operation::stage("budget");
    // Copies stay with their source when both are chosen.
    let apart: Vec<String> = (s.linked.iter())
        .filter(|(c, m)| ids.contains(c) != ids.contains(m))
        .map(|(c, _)| c.clone())
        .collect();
    if !apart.is_empty() {
        let linked = Arc::make_mut(&mut s.linked);
        apart.iter().for_each(|c| {
            linked.remove(c);
        });
    }
    let draws: Vec<Draw> = ids
        .iter()
        .map(|id| Ok(s.get(id)?.draw(s)))
        .collect::<Res<_>>()?;
    let whole = Tree::swift(&draws)?;
    let extent = (draws.iter().filter_map(Draw::world_bounds))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .map_or(1., |(lo, hi)| (hi - lo).max_element());
    let mut units: Vec<Unit> = vec![];
    for (id, d) in ids.iter().zip(&draws) {
        if s.linked.contains_key(id) {
            continue;
        }
        let mut own = vec![id.clone()];
        own.extend(s.instances(id).map(str::to_owned));
        let f = d.mat.finish.as_deref();
        units.push(Unit {
            ids: own,
            draw: d.clone(),
            tris: d.mesh.indices.len() / 3,
            samples: vec![],
            area: 0.,
            size: 0.,
            like: None,
            old: None,
            loose: ship::level::loose(&d.mesh),
            clear: f.is_some_and(|f| f.strength > 0. || see_through(f)),
            glass: f.is_some_and(see_through),
            levels: vec![],
        });
    }
    // Where each part can be seen.
    units.par_iter_mut().try_for_each(|u| -> Res<()> {
        let (surface, of, shells) = welded(&u.draw);
        let mut all = samples(&surface, &of, shells, 160);
        let sheet = intake::shell::inspect(&u.draw.mesh).open * 3 > u.tris;
        for s in &mut all {
            let see = |n: Vec3| paint::open(&whole, &draws, s.p + n * 1e-4 * extent, n, extent, 12);
            let seen = if sheet {
                see(s.n).max(see(-s.n))
            } else {
                see(s.n)
            };
            s.w *= seen.max(0.02);
        }
        u.area = all.iter().map(|s| s.w).sum::<f32>() * u.ids.len() as f32;
        u.size = u.draw.world_bounds().map_or(0., |(a, b)| a.distance(b));
        u.samples = all;
        u.old = Tree::swift(std::slice::from_ref(&u.draw))
            .ok()
            .map(Arc::new);
        crate::operation::checkpoint()
    })?;
    for u in &mut units {
        let k = (focus.iter().filter(|f| u.ids.contains(&f.0))).map(|f| f.1);
        u.area *= k.fold(1., |a, b| a * b);
        // Lamps and screens draw the eye.
        if u.draw.mat.finish.as_ref().is_some_and(|f| f.strength > 0.) {
            u.area *= 3.;
        }
    }
    for i in 0..units.len() {
        let like = (0..i)
            .filter(|&j| units[j].like.is_none())
            .find_map(|j| alike(&units[j], &units[i]).map(|m| (j, m)));
        units[i].like = like;
    }
    units
        .par_iter_mut()
        .filter(|u| u.like.is_none())
        .try_for_each(|u| u.offer(limit, cards, size.is_some()))?;
    for i in 0..units.len() {
        let Some((j, m)) = units[i].like else {
            continue;
        };
        let own = units[i].draw.clone();
        let local = own.matrix.inverse() * m * units[j].draw.matrix;
        let mut levels = units[j].levels.clone();
        for l in &mut levels {
            l.way = match &l.way {
                Way::Own(mesh) => Way::Own(Arc::new(moved(mesh, local))),
                Way::Card(sheet, sides) => {
                    let (p, _, _) = welded(&own);
                    let points: Vec<_> = units[i].samples.iter().map(|s| (s.p, s.w)).collect();
                    let _ = sheet;
                    Way::Card(
                        Sheet::fit(&points, &p.0, None).facing(&units[i].samples),
                        *sides,
                    )
                }
                w => through(m, w),
            };
        }
        units[i].levels = levels;
    }
    // Small parts on a larger one can live on in its picture.
    let trees: Vec<Option<Arc<Tree>>> = units.iter().map(|u| u.old.clone()).collect();
    let boxes: Vec<_> = (units.iter())
        .map(|u| u.draw.world_bounds().unwrap_or_default())
        .collect();
    let hosts = |i: usize| -> Option<(usize, f32, f32)> {
        let u = &units[i];
        if u.glass || size.is_none() {
            return None;
        }
        let near = 0.02 * extent;
        let mut votes: BTreeMap<usize, (f32, f32, f32)> = BTreeMap::new();
        let others: Vec<usize> = (0..units.len())
            .filter(|&j| j != i && units[j].area > 3. * u.area && !units[j].clear)
            .collect();
        let far = |j: usize, p: Vec3| {
            let (lo, hi) = boxes[j];
            (lo - p).max(p - hi).max(Vec3::ZERO).length()
        };
        let all: f32 = u.samples.iter().map(|s| s.w).sum();
        let seen = 0.15 * u.samples.iter().map(|s| s.w).fold(0., f32::max);
        for s in u.samples.iter().step_by(8) {
            for &j in others.iter().filter(|&&j| far(j, s.p) < near) {
                if let Some(h) = trees[j].as_ref()?.nearest(s.p, None, near) {
                    let v = votes.entry(j).or_default();
                    v.0 += s.w * 8.;
                    v.2 += s.w * 8. * (1. - h.distance / near);
                    if s.w > seen {
                        v.1 = v.1.max(h.distance);
                    }
                }
            }
        }
        // The one it lies on, not one behind that.
        let (j, (share, high, _)) = votes.into_iter().max_by(|a, b| a.1.2.total_cmp(&b.1.2))?;
        // Stripes and badges are flush, handles and bolts are missed more.
        let flush = u.size < 0.3 * extent || high < 0.15 * near;
        // A lamp that only lives in a picture does not glow.
        let dark = if u.clear { 0.4 } else { 0. };
        let error = 0.1 + 0.7 * (high / near).min(1.) + dark;
        (share > 0.8 * all && flush).then_some((j, high, error))
    };
    let homes: Vec<_> = (0..units.len()).into_par_iter().map(hosts).collect();
    for (u, home) in units.iter_mut().zip(&homes) {
        // A hole in the model is worse than a crude part.
        u.levels.push(Level {
            tris: 0,
            error: GONE,
            way: Way::Gone,
        });
        if let Some((j, high, error)) = *home {
            let way = Way::Into(j, high);
            u.levels.push(Level {
                tris: 0,
                error,
                way,
            });
        }
        for l in &mut u.levels {
            l.error *= u.area;
            l.tris *= u.ids.len();
        }
    }
    let mut clusters = match size {
        Some(_) => clusters(s, &units, &trees, (extent, cards), limit)?,
        None => vec![],
    };
    // Parts of a cluster lie so close that coarse ones cut through each other.
    for &i in clusters.iter().flat_map(|c| &c.units) {
        let rough = |l: &&mut Level| !matches!(l.way, Way::Same | Way::Gone | Way::Into(..));
        units[i]
            .levels
            .iter_mut()
            .filter(rough)
            .for_each(|l| l.error *= 3.);
    }
    let mut picks = share_out(&units, &clusters, limit);
    let total: f32 = units.iter().map(|u| u.area).sum();
    // Nothing may hang in the air: what held it comes back.
    let links = touching(&units, &trees, extent);
    // A repair can also make things worse, so the best round counts.
    let mut best: Option<(f32, Picks)> = None;
    for _ in 0..12 {
        let lost = homeless(&units, &clusters, &picks);
        let missing = gaps(&units, &clusters, &picks, &links);
        let (rough, off) = covers(&units, &clusters, &picks, (&whole, &draws), extent);
        let alone = lost.iter().chain(&missing).map(|&i| units[i].area);
        let faults = lost.len() + missing.len() + rough.len();
        let off = off + alone.sum::<f32>() + 0.01 * total * faults as f32;
        if best.as_ref().is_none_or(|b| off < b.0) {
            best = Some((off, picks.clone()));
        }
        if missing.is_empty() && rough.is_empty() && lost.is_empty() {
            break;
        }
        for i in lost {
            let gone = GONE * units[i].area;
            let into = units[i]
                .levels
                .iter_mut()
                .filter(|l| matches!(l.way, Way::Into(..)));
            into.for_each(|l| l.error = gone);
        }
        for i in missing {
            units[i].levels.iter_mut().for_each(|l| l.error *= 5.);
        }
        for (i, window) in rough {
            let area = match i.checked_sub(units.len()) {
                Some(c) => clusters[c].units.iter().map(|&i| units[i].area).sum(),
                None => units[i].area,
            };
            let (levels, k) = match i.checked_sub(units.len()) {
                Some(c) => (&mut clusters[c].levels, picks.whole[c].unwrap_or(0)),
                None => (&mut units[i].levels, picks.parts[i]),
            };
            // Still better than no part at all, and the largest parts carry
            // the model even when they hide a small one, but not a window.
            let most = match (area > 0.1 * total, window) {
                (true, false) => 0.5,
                (true, true) => 1.2,
                _ => 0.8 * GONE,
            } * area;
            let tris = levels[k].tris;
            let coarse = levels.iter_mut().filter(|l| l.tris <= tris && l.tris > 0);
            coarse.for_each(|l| l.error = (3. * l.error + 1e-6).min(most.max(l.error)));
            // Taken apart, the same few triangles look no better.
            if let Some(c) = i.checked_sub(units.len()) {
                for &m in &clusters[c].units {
                    let most = 0.8 * GONE * units[m].area;
                    let coarse = |l: &&mut Level| l.tris <= tris && matches!(l.way, Way::Shape(_));
                    let coarse = units[m].levels.iter_mut().filter(coarse);
                    coarse.for_each(|l| l.error = (3. * l.error).min(most.max(l.error)));
                }
            }
        }
        let next = share_out(&units, &clusters, limit);
        if next == std::mem::replace(&mut picks, next.clone()) {
            break;
        }
    }
    let picks = best.map_or(picks, |b| b.1);
    apply(
        s,
        units,
        &clusters,
        picks,
        Told {
            extent,
            before,
            limit,
            size,
            one,
            name,
        },
    )
}
/// Which parts touch each other.
fn touching(units: &[Unit], trees: &[Option<Arc<Tree>>], extent: f32) -> Vec<Vec<usize>> {
    let near = 0.004 * extent;
    let bounds: Vec<_> = (units.iter())
        .map(|u| u.draw.world_bounds().unwrap_or_default())
        .collect();
    let one = |a: usize| -> Vec<usize> {
        let (lo, hi) = (bounds[a].0 - near, bounds[a].1 + near);
        let near_by = (0..units.len()).filter(|&b| {
            let (l, h) = bounds[b];
            b != a && l.cmple(hi).all() && h.cmpge(lo).all()
        });
        near_by
            .filter(|&b| {
                let m = units[a].draw.matrix;
                let v = &units[a].draw.mesh.positions;
                let step = (v.len() / 1500).max(1);
                let spots = v
                    .iter()
                    .step_by(step)
                    .map(|p| m.transform_point3((*p).into()));
                let mut spots = spots.chain(units[a].samples.iter().map(|s| s.p));
                let (l, h) = (bounds[b].0 - near, bounds[b].1 + near);
                trees[b].as_ref().is_some_and(|t| {
                    spots.any(|p| {
                        p.cmpge(l).all() && p.cmple(h).all() && t.nearest(p, None, near).is_some()
                    })
                })
            })
            .collect()
    };
    let half: Vec<Vec<usize>> = (0..units.len()).into_par_iter().map(one).collect();
    let mut all = half.clone();
    for (a, list) in half.iter().enumerate() {
        list.iter().for_each(|&b| all[b].push(a));
    }
    all
}
/// Parts that are gone although others hang on them.
fn gaps(units: &[Unit], clusters: &[Cluster], picks: &Picks, links: &[Vec<usize>]) -> Vec<usize> {
    let mut here: Vec<bool> = (units.iter().zip(&picks.parts))
        .map(|(u, &k)| u.levels[k].tris > 0)
        .collect();
    for (c, _) in clusters
        .iter()
        .zip(&picks.whole)
        .filter(|(_, w)| w.is_some())
    {
        c.units.iter().for_each(|&i| here[i] = true);
    }
    // From the largest group that holds together, the shortest way to others.
    let groups = |ok: &dyn Fn(usize) -> bool| {
        let mut of = vec![usize::MAX; units.len()];
        let mut areas = vec![];
        for i in 0..units.len() {
            if of[i] != usize::MAX || !ok(i) {
                continue;
            }
            let (mut stack, mut area) = (vec![i], 0.);
            of[i] = areas.len();
            while let Some(a) = stack.pop() {
                area += units[a].area;
                for &b in links[a].iter().filter(|&&b| ok(b)) {
                    if of[b] == usize::MAX {
                        of[b] = areas.len();
                        stack.push(b);
                    }
                }
            }
            areas.push(area);
        }
        (of, areas)
    };
    let (of, areas) = groups(&|i| here[i]);
    let Some(main) = (0..areas.len()).max_by(|&a, &b| areas[a].total_cmp(&areas[b])) else {
        return vec![];
    };
    let mut from: Vec<Option<usize>> = vec![None; units.len()];
    let mut queue: std::collections::VecDeque<usize> =
        (0..units.len()).filter(|&i| of[i] == main).collect();
    queue.iter().for_each(|&i| from[i] = Some(i));
    let mut out = std::collections::BTreeSet::new();
    let mut reached = vec![false; areas.len()];
    while let Some(a) = queue.pop_front() {
        if here[a] && of[a] != main && !std::mem::replace(&mut reached[of[a]], true) {
            let mut b = a;
            while from[b] != Some(b) {
                b = from[b].unwrap();
                if !here[b] {
                    out.insert(b);
                }
            }
        }
        for &b in &links[a] {
            if from[b].is_none() {
                from[b] = Some(a);
                queue.push_back(b);
            }
        }
    }
    out.into_iter().collect()
}
/// Parts that would move into the picture of one that is not there itself.
fn homeless(units: &[Unit], clusters: &[Cluster], picks: &Picks) -> Vec<usize> {
    let whole = |i: usize| {
        let mut pairs = clusters.iter().zip(&picks.whole);
        pairs.any(|(c, w)| w.is_some() && c.units.contains(&i))
    };
    let way = |i: usize| &units[i].levels[picks.parts[i]].way;
    let lost = |&i: &usize| {
        let mut at = i;
        for _ in 0..8 {
            match way(at) {
                _ if whole(at) => return false,
                Way::Into(j, _) => at = *j,
                Way::Gone | Way::Card(..) => return true,
                _ => return false,
            }
        }
        true
    };
    let guests = (0..units.len()).filter(|&i| matches!(way(i), Way::Into(..)) && !whole(i));
    let cost = |i: usize| {
        let l = &units[i].levels[picks.parts[i]];
        l.error < 0.99 * GONE * units[i].area
    };
    guests.filter(|&i| cost(i)).filter(lost).collect()
}
/// Parts, and then clusters, whose new shape hides something of another part
/// that was in plain sight, such as a lamp that swallows its glass, and
/// whether that was a window. Also the visible area that looks wrong.
fn covers(
    units: &[Unit],
    clusters: &[Cluster],
    picks: &Picks,
    (whole, draws): (&Tree, &[Draw]),
    extent: f32,
) -> (Vec<(usize, bool)>, f32) {
    let mut owner: Vec<usize> = (0..units.len()).collect();
    let mut ways: Vec<&Way> = (units.iter().zip(&picks.parts))
        .map(|(u, &k)| &u.levels[k].way)
        .collect();
    for (i, (c, k)) in clusters.iter().zip(&picks.whole).enumerate() {
        if let Some(k) = k {
            for &u in &c.units {
                (owner[u], ways[u]) = (units.len() + i, &Way::Gone);
            }
            ways[c.units[0]] = &c.levels[*k].way;
        }
    }
    let (mut whose, mut now) = (vec![], vec![]);
    for (i, u) in units.iter().enumerate().filter(|(_, u)| !u.loose) {
        now.push(match ways[i] {
            Way::Same => u.draw.clone(),
            Way::Own(mesh) => Draw {
                mesh: mesh.clone(),
                ..u.draw.clone()
            },
            Way::Shape(p) => place(plain(p)),
            _ => continue,
        });
        whose.push(i);
    }
    let Ok(tree) = Tree::swift(&now) else {
        return (vec![], f32::MAX);
    };
    // How far each place that can be seen is from what is there now.
    let off = |i: usize| {
        let u = &units[i];
        let host = match ways[i] {
            Way::Into(j, _) if owner[i] == i => owner[*j],
            _ => owner[i],
        };
        let reach = 0.03 * extent;
        let (mut bad, mut all) = (0., 1e-20);
        for s in u.samples.iter().step_by(2) {
            all += s.w;
            let from = s.p + s.n * reach;
            let first = whole.cast(draws, from, -s.n, 2. * reach);
            if first.is_none_or(|h| (h.distance - reach).abs() > 1e-3 * extent) {
                continue;
            }
            let k = tree.cast(&now, from, -s.n, 2. * reach).map_or(1., |h| {
                let far = (h.distance / reach - 1.).abs();
                let bend = (1. - h.normal.dot(s.n)).clamp(0., 1.);
                let other = owner[whose[h.object]] != host;
                (far + 0.5 * bend + if other { 0.5 } else { 0. }).min(1.)
            });
            bad += s.w * k;
        }
        bad / all * u.area * if u.glass { 2. } else { 1. }
    };
    let off: Vec<f32> = (0..units.len())
        .into_par_iter()
        .map(|i| {
            let card = match owner[i].checked_sub(units.len()) {
                Some(c) => ways[clusters[c].units[0]],
                None => ways[i],
            };
            match card {
                Way::Card(..) => 0.25 * units[i].area,
                _ if units[i].loose => 0.,
                _ => off(i),
            }
        })
        .collect();
    let votes: Vec<Vec<(usize, f32)>> = (units.par_iter().enumerate())
        .map(|(i, u)| {
            let shown = matches!(ways[i], Way::Same | Way::Own(_) | Way::Shape(_));
            let flat = owner[i]
                .checked_sub(units.len())
                .is_some_and(|c| matches!(ways[clusters[c].units[0]], Way::Card(..)));
            if flat || u.loose || (owner[i] == i && !shown) {
                return vec![];
            }
            // Look back at each place from a little above it.
            let reach = 0.06 * u.size;
            let mut hid: BTreeMap<usize, f32> = BTreeMap::new();
            let mut all = 0.;
            for s in u.samples.iter().step_by(2) {
                all += s.w;
                let from = s.p + s.n * reach;
                let first = whole.cast(draws, from, -s.n, 2. * reach);
                if first.is_none_or(|h| (h.distance - reach).abs() > 1e-3 * u.size) {
                    continue;
                }
                if let Some(h) = tree.cast(&now, from, -s.n, 2. * reach) {
                    let o = owner[whose[h.object]];
                    let near = h.distance < 1.4 * reach;
                    if o != owner[i] && near {
                        // The other one rose, or this one sank below it.
                        let full = |i: usize| matches!(ways[i], Way::Same);
                        let rose = h.distance < reach - 1e-3 * u.size;
                        let other = full(i) || (rose && !full(whose[h.object]));
                        *hid.entry(if other { o } else { owner[i] }).or_default() += s.w;
                    }
                }
            }
            hid.into_iter().filter(|h| h.1 > 0.05 * all).collect()
        })
        .collect();
    let mut out: BTreeMap<usize, bool> = BTreeMap::new();
    let votes = votes.into_iter().zip(units);
    for (i, window) in votes.flat_map(|(v, u)| v.into_iter().map(|v| (v.0, u.glass))) {
        if i >= units.len() {
            *out.entry(i).or_default() |= window;
        } else if !matches!(ways[i], Way::Same) {
            // Twins stay twins.
            let first = |i: usize| units[i].like.map_or(i, |l| l.0);
            for j in (0..units.len()).filter(|&j| first(j) == first(i) && owner[j] == j) {
                *out.entry(j).or_default() |= window;
            }
        }
    }
    (out.into_iter().collect(), off.iter().sum())
}
const GONE: f32 = 2.5;
fn clusters(
    s: &Scene,
    units: &[Unit],
    trees: &[Option<Arc<Tree>>],
    (extent, cards): (f32, bool),
    limit: usize,
) -> Res<Vec<Cluster>> {
    let joint = |u: &Unit| (s.rig.is_bound(&u.ids[0]), s.rig.rigid_joint(&u.ids[0]));
    // Where the copies of each part are, seen from the first.
    let spots: Vec<Vec<(Mat4, Option<usize>)>> = (units.iter())
        .map(|u| {
            let back = u.draw.matrix.inverse();
            let at = |id: &String| {
                let m = s.objects[id].draw(s).matrix * back;
                (m, s.rig.rigid_joint(id))
            };
            u.ids.iter().map(at).collect()
        })
        .collect();
    // Copies of a whole, such as four wheels, stay copies.
    let along = |a: usize, b: usize| {
        let (a, b) = (&spots[a], &spots[b]);
        let same = |x: &(Mat4, _), y: &(Mat4, _)| {
            x.1 == y.1 && x.0.abs_diff_eq(y.0, 1e-3 * extent.max(1e-3))
        };
        a.len() == b.len() && a.iter().all(|x| b.iter().any(|y| same(x, y)))
    };
    let fit = |u: &Unit| {
        let j = joint(u);
        let holed = u
            .draw
            .mat
            .finish
            .as_ref()
            .is_some_and(|f| f.cutout.is_some());
        !holed && (u.tris >= 60 || u.clear) && j.0 == j.1.is_some()
    };
    let list: Vec<usize> = (0..units.len()).filter(|&i| fit(&units[i])).collect();
    let touch = |a: usize, b: usize| {
        let (u, v) = (&units[a], &units[b]);
        if v.clear || u.size < 0.45 * v.size && !u.clear || joint(u) != joint(v) || !along(a, b) {
            return false;
        }
        let near = 0.05 * u.size.min(v.size);
        let bounds = v.draw.world_bounds().unwrap_or_default();
        // Windows touch their frame along the edge only.
        let share = if u.clear {
            let own = u.draw.world_bounds().unwrap_or_default();
            let within = own.0.cmpge(bounds.0 - near).all() && own.1.cmple(bounds.1 + near).all();
            if within { 0.1 } else { 2. }
        } else {
            0.6
        };
        let (mut all, mut hit) = (0., 0.);
        for s in u.samples.iter().step_by(4) {
            all += s.w;
            let far = (bounds.0 - s.p)
                .max(s.p - bounds.1)
                .max(Vec3::ZERO)
                .length();
            let tree = trees[b].as_ref().filter(|_| far < near);
            if tree.is_some_and(|t| t.nearest(s.p, None, near).is_some()) {
                hit += s.w;
            }
        }
        hit > share * all
    };
    // Hubs, rims and lamp glass share the axis of the round part around them.
    let axes: Vec<Option<(Vec3, Vec3)>> = (units.par_iter())
        .map(|u| {
            let round = turn::axis(&[welded(&u.draw).0], &u.samples)?;
            (!u.clear).then_some((round.0.z_axis, round.1))
        })
        .collect();
    let inside = |a: usize, b: usize| {
        let (u, v) = (&units[a], &units[b]);
        let Some((axis, c)) = axes[b] else {
            return false;
        };
        let flat = u.levels.iter().any(|l| matches!(l.way, Way::Card(..)));
        if flat || u.size < 0.15 * v.size || joint(u) != joint(v) || !along(a, b) {
            return false;
        }
        let (own, all) = (
            u.draw.world_bounds().unwrap_or_default(),
            v.draw.world_bounds().unwrap_or_default(),
        );
        let off = (own.0 + own.1) / 2. - c;
        let room = 0.1 * v.size;
        (off - axis * off.dot(axis)).length() < 0.05 * v.size
            && own.0.cmpge(all.0 - room).all()
            && own.1.cmple(all.1 + room).all()
    };
    // Around the largest part, those that lie on it and not on each other.
    let mut order = list;
    order.sort_by(|&a, &b| {
        let size = units[b].area.total_cmp(&units[a].area);
        (units[a].clear.cmp(&units[b].clear))
            .then(size)
            .then(a.cmp(&b))
    });
    let mut sets = vec![];
    while !order.is_empty() {
        let main = order.remove(0);
        let on: Vec<bool> = (order.par_iter())
            .map(|&a| touch(a, main) || inside(a, main))
            .collect();
        let mut set = vec![main];
        set.extend(
            order
                .iter()
                .zip(&on)
                .filter(|(_, on)| **on)
                .map(|(&a, _)| a),
        );
        order.retain(|a| !set.contains(a));
        if set.len() > 1 && units[main].size > 0.02 * extent {
            sets.push(set);
        }
    }
    // Many small pieces of one kind, such as spokes, on one flat picture.
    let mut kinds: BTreeMap<(&str, usize), Vec<usize>> = BTreeMap::new();
    for i in (0..units.len()).filter(|&i| cards && !units[i].clear && units[i].ids.len() == 1) {
        let id = units[i].ids[0].trim_end_matches(|c: char| c.is_ascii_digit());
        if id.len() < units[i].ids[0].len() && !sets.iter().any(|s| s.contains(&i)) {
            kinds.entry((id, units[i].tris)).or_default().push(i);
        }
    }
    let rows = kinds.into_values().filter_map(|set| {
        let first = &units[set[0]];
        let same = |&i: &usize| {
            let mat = |u: &Unit| &s.objects[&u.ids[0]].mat;
            joint(&units[i]) == joint(first) && mat(&units[i]) == mat(first)
        };
        if set.len() < 6 || !set.iter().all(same) {
            return None;
        }
        let points: Vec<_> = (set.iter())
            .flat_map(|&i| units[i].samples.iter().step_by(4).map(|s| (s.p, s.w)))
            .collect();
        let corners: Vec<Vec3> = set
            .iter()
            .flat_map(|&i| welded(&units[i].draw).0.0)
            .collect();
        let area: f32 = set.iter().map(|&i| units[i].area).sum();
        let sheet = Sheet::fit(&points, &corners, None);
        let slim = sheet.deep / (2. * sheet.half.min_element()).max(1e-9);
        let levels = [(1, 0.10 + 1.1 * slim), (2, 0.08 + 0.8 * slim)].map(|(sides, error)| Level {
            tris: sheet.mesh(&corners, sides).indices.len() / 3,
            error: error * area,
            way: Way::Card(sheet.clone(), sides),
        });
        let levels = levels.to_vec();
        (slim < 0.4).then_some(Cluster { units: set, levels })
    });
    let rows: Vec<Cluster> = rows.collect();
    // The largest part gives the name.
    let one = |set: Vec<usize>| -> Res<Option<Cluster>> {
        let copies = units[set[0]].ids.len();
        let draws: Vec<Draw> = set.iter().map(|&i| units[i].draw.clone()).collect();
        let fine = 96. * (3. * units[set[0]].size / extent).sqrt();
        let skin = intake::fused(&draws, fine.clamp(40., 96.) as usize).ok();
        let area: f32 = set.iter().map(|&i| units[i].area).sum();
        // Windows in a solid skin are painted on.
        let glass: f32 = (set.iter().map(|&i| &units[i]))
            .filter(|u| u.clear)
            .map(|u| 0.4 * u.area)
            .sum();
        let mut samples = vec![];
        for &i in &set {
            let own: f32 = units[i].samples.iter().map(|s| s.w).sum();
            let k = units[i].area / own.max(1e-20);
            // Seen from outside, a thin band is as solid as what is under it.
            let deep = units[set[0]]
                .samples
                .iter()
                .map(|s| s.deep)
                .fold(0., f32::max);
            samples.extend(units[i].samples.iter().map(|s| Sample {
                w: s.w * k,
                deep: s.deep.max(deep * 0.6),
                ..*s
            }));
        }
        let whole = Unit {
            samples,
            ids: vec![],
            draw: draws[0].clone(),
            tris: 0,
            area,
            size: 0.,
            like: None,
            old: Tree::swift(&draws).ok().map(Arc::new),
            clear: false,
            glass: false,
            loose: false,
            levels: vec![],
        };
        let mut levels = vec![];
        if let Some(skin) = skin {
            whole.shapes(&skin, limit.min(4000), 0.06, &mut levels)?;
        }
        let all: Vec<Surface> = draws.iter().map(|d| welded(d).0).collect();
        let round = turn::turned(&all, &whole.samples, limit.min(4000));
        whole.even(round, 0.04, &mut levels);
        if cards {
            levels.extend(flat(&all, all.len() + 3, &whole.samples));
        }
        for l in &mut levels {
            l.error = l.error * area + glass;
            l.tris *= copies;
        }
        Ok((!levels.is_empty()).then_some(Cluster { units: set, levels }))
    };
    let all = sets.into_par_iter().map(one).collect::<Res<Vec<_>>>()?;
    Ok(all.into_iter().flatten().chain(rows).collect())
}
fn moved(mesh: &Mesh, m: Mat4) -> Mesh {
    let mut out = mesh.clone();
    let turn = Mat3::from_mat4(m).inverse().transpose();
    for p in &mut out.positions {
        *p = m.transform_point3(Vec3::from(*p)).into();
    }
    for n in &mut out.normals {
        *n = (turn * Vec3::from(*n)).normalize_or(Vec3::Z).into();
    }
    if m.determinant() < 0. {
        out.indices
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .for_each(|t| t.swap(1, 2));
    }
    out
}
/// A level for every part, or for its cluster as a whole.
#[derive(Clone, PartialEq)]
struct Picks {
    parts: Vec<usize>,
    whole: Vec<Option<usize>>,
}
/// The same price per triangle everywhere, as low as the limit allows, and
/// then what is left on the single changes that help most.
fn share_out(units: &[Unit], clusters: &[Cluster], limit: usize) -> Picks {
    let best = |l: &[Level], price: f64| {
        let cost = |l: &Level| l.error as f64 + price * l.tris as f64;
        let k = (0..l.len())
            .min_by(|&a, &b| (cost(&l[a]).total_cmp(&cost(&l[b]))).then(l[a].tris.cmp(&l[b].tris)));
        let k = k.unwrap_or(0);
        (k, cost(&l[k]), l[k].tris)
    };
    let at = |price: f64| {
        let all: Vec<_> = units.iter().map(|u| best(&u.levels, price)).collect();
        let mut tris: usize = all.iter().map(|b| b.2).sum();
        let whole = (clusters.iter())
            .map(|c| {
                let own = c.units.iter().map(|&i| (all[i].1, all[i].2));
                let own = own.fold((0., 0), |a, b| (a.0 + b.0, a.1 + b.1));
                let one = best(&c.levels, price);
                (one.1 < own.0).then(|| {
                    tris = tris + one.2 - own.1;
                    one.0
                })
            })
            .collect();
        let parts = all.into_iter().map(|b| b.0).collect();
        (Picks { parts, whole }, tris)
    };
    let (mut lo, mut hi) = (-60f64, 40f64);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.;
        if at(mid.exp()).1 > limit {
            lo = mid
        } else {
            hi = mid
        }
    }
    let (mut picks, used) = at(hi.exp());
    let mut left = limit.saturating_sub(used);
    // Twins move together, or a model looks lopsided.
    let mut twins: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let inside: std::collections::HashSet<usize> = (clusters.iter().zip(&picks.whole))
        .filter(|(_, w)| w.is_some())
        .flat_map(|(c, _)| c.units.iter().copied())
        .collect();
    for i in (0..units.len()).filter(|i| !inside.contains(i)) {
        let first = units[i].like.map_or(i, |l| l.0);
        twins.entry(first).or_default().push(i);
    }
    loop {
        // What gets better, by how much, to which level, for how many more.
        let mut best = (0., None::<(Result<usize, usize>, usize, isize)>);
        let mut offer = |who, levels: &[&[Level]], now: usize| {
            let sum = |k: usize| {
                let l = levels.iter().map(|l| &l[k]);
                l.fold((0, 0f32), |a, l| (a.0 + l.tris, a.1 + l.error))
            };
            let have = sum(now);
            for k in 0..levels.iter().map(|l| l.len()).min().unwrap_or(0) {
                let l = sum(k);
                let gain = have.1 - l.1;
                if l.0 <= have.0 + left && gain > best.0 && gain > have.1 * 1e-3 {
                    best = (gain, Some((who, k, l.0 as isize - have.0 as isize)));
                }
            }
        };
        for (&first, list) in &twins {
            let now = picks.parts[list[0]];
            if list
                .iter()
                .all(|&i| picks.parts[i] == now && now < units[i].levels.len())
            {
                let levels: Vec<&[Level]> = list.iter().map(|&i| &units[i].levels[..]).collect();
                offer(Ok(first), &levels, now);
            }
        }
        for (k, c) in clusters.iter().enumerate() {
            if let Some(now) = picks.whole[k] {
                offer(Err(k), &[&c.levels], now);
            }
        }
        let Some((who, k, price)) = best.1 else {
            return picks;
        };
        match who {
            Ok(first) => twins[&first].iter().for_each(|&i| picks.parts[i] = k),
            Err(c) => picks.whole[c] = Some(k),
        }
        left = (left as isize - price) as usize;
    }
}
struct Told<'a> {
    extent: f32,
    before: usize,
    limit: usize,
    size: Option<u32>,
    one: bool,
    name: &'a str,
}
fn apply(
    s: &mut Scene,
    mut units: Vec<Unit>,
    clusters: &[Cluster],
    picks: Picks,
    t: Told,
) -> Res<()> {
    let mut ways: Vec<Way> = (units.iter().zip(&picks.parts))
        .map(|(u, &k)| u.levels[k].way.clone())
        .collect();
    // Members of one skin, by the part that gives it its name.
    let mut skins: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (c, k) in clusters.iter().zip(&picks.whole) {
        if let Some(k) = k {
            for &i in &c.units[1..] {
                ways[i] = Way::Into(c.units[0], 0.);
            }
            ways[c.units[0]] = c.levels[*k].way.clone();
            skins.insert(c.units[0], c.units[1..].to_vec());
        }
    }
    // Two pictures in one plane would flicker.
    let mut planes: Vec<(Vec3, Vec3, f32)> = vec![];
    for way in &mut ways {
        let Way::Card(sheet, sides) = way else {
            continue;
        };
        let (out, wide) = (sheet.axes.z_axis, sheet.half.length());
        let offsets: &[f32] = if *sides > 1 { &[0.3, -0.3] } else { &[0.] };
        let room = 0.0015 * t.extent;
        for _ in 0..12 {
            let clash = |z: &f32| {
                let p = sheet.middle + out * *z * sheet.deep;
                planes.iter().any(|(q, n, r)| {
                    n.dot(out).abs() > 0.99
                        && (p - *q).dot(*n).abs() < 0.9 * room
                        && p.distance(*q) < r + wide
                })
            };
            if !offsets.iter().any(clash) {
                break;
            }
            sheet.middle += out * room;
        }
        planes.extend(
            offsets
                .iter()
                .map(|z| (sheet.middle + out * *z * sheet.deep, out, wide)),
        );
    }
    let merged = |i: usize| skins.values().any(|m| m.contains(&i));
    units.iter_mut().for_each(|u| u.levels.clear());
    // A home that went away itself passes its guests on, or loses them.
    let home = |i: usize| -> Option<(usize, f32)> {
        let Way::Into(mut j, mut high) = ways[i] else {
            return None;
        };
        for _ in 0..8 {
            match ways[j] {
                Way::Into(k, h) => (j, high) = (k, high + h),
                Way::Gone => return None,
                // Between spokes a bolt would float.
                Way::Card(..) if !skins.contains_key(&j) => return None,
                _ => return Some((j, high)),
            }
        }
        None
    };
    let mut guests: BTreeMap<usize, Vec<(usize, f32)>> = BTreeMap::new();
    let (mut moved_in, mut fused, mut gone) = (0, 0, vec![]);
    for i in 0..units.len() {
        match (&ways[i], home(i)) {
            (_, Some((j, high))) => {
                guests.entry(j).or_default().push((i, high));
                if merged(i) {
                    fused += 1;
                } else {
                    moved_in += units[i].ids.len();
                }
            }
            (Way::Into(..), None) if merged(i) => fused += 1,
            (Way::Into(..) | Way::Gone, None) => gone.extend(units[i].ids.clone()),
            _ => (),
        }
    }
    let crease = if s.flat_style() { 0. } else { 62. };
    let (mut low, mut sources, mut whose) = (vec![], vec![], vec![]);
    let mut sheets = 0;
    let mut meshes: BTreeMap<usize, Arc<Mesh>> = BTreeMap::new();
    for (i, u) in units.iter().enumerate() {
        let back = u.draw.matrix.inverse();
        let mesh = match &ways[i] {
            Way::Same => u.draw.mesh.clone(),
            Way::Own(m) => m.clone(),
            Way::Shape(p) => {
                let world = crate::surface::shade(&plain(p), crease)?;
                let own = moved(&world, back);
                Arc::new(Mesh {
                    normals: own.normals.clone(),
                    ..crate::surface::project(&own)
                })
            }
            Way::Card(sheet, sides) => {
                let all = [i]
                    .into_iter()
                    .chain(skins.get(&i).into_iter().flatten().copied());
                let p: Vec<Vec3> = all.flat_map(|i| welded(&units[i].draw).0.0).collect();
                Arc::new(moved(&sheet.mesh(&p, *sides), back))
            }
            Way::Into(..) | Way::Gone => continue,
        };
        let pictured = u.draw.mat.textures().next().is_some();
        let bake = t.size.is_some()
            && !u.clear
            && !matches!(ways[i], Way::Card(..))
            && !u
                .draw
                .mat
                .finish
                .as_ref()
                .is_some_and(|f| f.cutout.is_some())
            && (guests.contains_key(&i) || t.one || (pictured && matches!(ways[i], Way::Shape(_))));
        if bake {
            let mut draws = vec![u.draw.clone()];
            let mut reach = 0f32;
            for &(g, high) in guests.get(&i).into_iter().flatten() {
                draws.push(units[g].draw.clone());
                reach = reach.max(high);
            }
            low.push((
                u.ids[0].clone(),
                Draw {
                    mesh: mesh.clone(),
                    ..u.draw.clone()
                },
            ));
            sources.push(paint::Source {
                draws,
                reach: reach * 1.3,
                gaps: matches!(ways[i], Way::Shape(_)),
            });
            whose.push(i);
        }
        meshes.insert(i, mesh);
    }
    let stem = t
        .name
        .split(',')
        .next()
        .unwrap_or("model")
        .trim_end_matches(['*', '.', '_', '-']);
    let stem = if stem.is_empty() || id(stem).is_err() {
        "model"
    } else {
        stem
    };
    let mut mats: BTreeMap<usize, String> = BTreeMap::new();
    if let (Some(size), false) = (t.size, low.is_empty()) {
        let (new, mat) = paint::bake(&low, &sources, size)?;
        let key = s.alloc_generated(&format!("{stem}_low"), mat)?;
        for (i, m) in whose.iter().zip(new) {
            meshes.insert(*i, Arc::new(m));
            mats.insert(*i, key.clone());
        }
    }
    let mut cards = vec![];
    let flat: Vec<(usize, &Sheet, usize)> = (ways.iter().enumerate())
        .filter_map(|(i, w)| match w {
            Way::Card(sheet, sides) => Some((i, sheet, *sides)),
            _ => None,
        })
        .collect();
    if !flat.is_empty() {
        // Large sheets need more texels than small ones.
        let size = t.size.unwrap_or(512) as usize;
        let mut sizes: Vec<usize> = (flat.iter())
            .map(|(_, sheet, _)| {
                let share = (2. * sheet.half.max_element() / t.extent).clamp(0.05, 1.);
                let side = size as f32 * share.sqrt() * 0.75;
                (side as usize).next_power_of_two().clamp(32, 512)
            })
            .collect();
        // All of them share one sheet, no larger than the picture of the rest.
        let area = |sizes: &[usize]| -> usize {
            (sizes.iter().zip(&flat)).map(|(s, f)| s * s * f.2).sum()
        };
        while area(&sizes) > 2 * size * size {
            // The one with the most texels for its size gives half of them.
            let fine = |k: &usize| sizes[*k] as f32 / flat[*k].1.half.max_element();
            let most = (0..sizes.len())
                .filter(|&k| sizes[k] > 16)
                .max_by(|a, b| fine(a).total_cmp(&fine(b)));
            let Some(k) = most else { break };
            sizes[k] /= 2;
        }
        let mut pictures = vec![];
        for (&(i, sheet, sides), &side) in flat.iter().zip(&sizes) {
            // With the small parts that live on it.
            let mut all = vec![i];
            all.extend(skins.get(&i).into_iter().flatten());
            all.extend(guests.get(&i).into_iter().flatten().map(|g| g.0));
            all.sort_unstable();
            all.dedup();
            let draws: Vec<Draw> = all.iter().map(|&i| units[i].draw.clone()).collect();
            pictures.push(sheet.picture(&draws, sides, side)?);
            sheets += units[i].ids.len();
            cards.push(units[i].ids[0].clone());
        }
        let own: Vec<_> = pictures.iter().map(|p| p.size).collect();
        let (at, (w, h)) = paint::pack(&own);
        let key = s.alloc_generated(
            &format!("{stem}_card"),
            paint::sheet(&pictures, &at, (w, h))?,
        )?;
        for ((&(i, ..), at), own) in flat.iter().zip(&at).zip(&own) {
            if let Some(mesh) = meshes.get_mut(&i) {
                for uv in &mut Arc::make_mut(mesh).uvs {
                    // Half a texel of room to the neighbors.
                    uv[0] = (at.0 as f32 + 0.5 + uv[0] * (own.0 as f32 - 1.)) / w as f32;
                    uv[1] = (at.1 as f32 + 0.5 + uv[1] * (own.1 as f32 - 1.)) / h as f32;
                }
            }
            mats.insert(i, key.clone());
        }
    }
    for (i, u) in units.iter().enumerate() {
        let Some(mesh) = meshes.get(&i) else {
            for id in u.ids.iter().rev() {
                drop_part(s, id)?;
            }
            continue;
        };
        if !Arc::ptr_eq(mesh, &u.draw.mesh) {
            // New shapes keep no stale regions of the old one.
            forget_regions(s, &u.ids[0]);
            if matches!(ways[i], Way::Card(..)) {
                u.ids.iter().for_each(|id| intake::forget(s, id));
                s.replace(&u.ids[0], mesh.clone())?;
                intake::grown(s, &u.ids[0], mesh);
            } else {
                s.replace(&u.ids[0], mesh.clone())?;
            }
        }
        if let Some(m) = mats.get(&i) {
            let objects = Arc::make_mut(&mut s.objects);
            for id in &u.ids {
                objects.get_mut(id).unwrap().mat = m.clone();
            }
        }
    }
    s.prune_generated()?;
    s.texture_budget()?;
    let ids: Vec<&String> = units.iter().flat_map(|u| &u.ids).collect();
    let now: usize = (ids.iter().filter_map(|id| s.objects.get(*id)))
        .map(Object::tris)
        .sum();
    if now > t.limit {
        return Err(format!(
            "budget reached {now} instead of {}, please report this",
            t.limit
        ));
    }
    let mut told = format!("{} {} to {now} triangles of {}", t.name, t.before, t.limit);
    if sheets > 0 {
        let few = cards.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
        let more = if cards.len() > 4 { ", .." } else { "" };
        told += &format!(", {sheets} as flat pictures ({few}{more})");
    }
    if moved_in > 0 {
        told += &format!(", {moved_in} small parts moved into the picture under them");
    }
    if fused > 0 {
        told += &format!(", {fused} grown into the part they lie on");
    }
    if !gone.is_empty() {
        let few = gone.iter().take(6).cloned().collect::<Vec<_>>().join(", ");
        let more = if gone.len() > 6 { ", .." } else { "" };
        told += &format!(", {} left out ({few}{more})", gone.len());
    }
    say(told);
    Ok(())
}
fn forget_regions(s: &mut Scene, name: &str) {
    s.regions.retain(|_, r| r.object != name);
}
fn drop_part(s: &mut Scene, name: &str) -> Res<()> {
    forget_regions(s, name);
    // What was snapped to it stays where it is.
    s.attachments.retain(|_, a| a.parent != name);
    s.remove(name)
}

fn by_hand(s: &mut Scene, name: &str, opts: &[&str]) -> Res<()> {
    let mut o = Options::parse(opts, &["axis", "sides", "texture", "name"])?;
    let axis = match o.take("axis") {
        None | Some("auto") => None,
        Some("x") => Some(Vec3::X),
        Some("y") => Some(Vec3::Y),
        Some("z") => Some(Vec3::Z),
        _ => return Err("axis=auto|x|y|z".into()),
    };
    let sides = o.count("sides", 1, 2)?.unwrap_or(1);
    let side = o.count("texture", 16, 2048)?.unwrap_or(256);
    let ids = s.select(name)?;
    let new = o.take("name").map_or_else(|| ids[0].clone(), str::to_owned);
    id(&new)?;
    if s.objects.contains_key(&new) && !ids.contains(&new) {
        return Err(format!("{new} is another part, choose name=ID"));
    }
    let draws: Vec<Draw> = ids
        .iter()
        .map(|id| Ok(s.get(id)?.draw(s)))
        .collect::<Res<_>>()?;
    let (mut points, mut all) = (vec![], vec![]);
    let mut before = 0;
    for d in &draws {
        let (surface, of, shells) = welded(d);
        points.extend(
            samples(&surface, &of, shells, 160)
                .iter()
                .map(|s| (s.p, s.w)),
        );
        all.extend(surface.0);
        before += d.mesh.indices.len() / 3;
    }
    let sheet = Sheet::fit(&points, &all, axis);
    let picture = sheet.picture(&draws, sides, side)?;
    let size = picture.size;
    let mat = paint::sheet(&[picture], &[(0, 0)], size)?;
    let joint = ids.iter().find_map(|id| s.rig.rigid_joint(id));
    let middle = sheet.middle;
    let mesh = Arc::new(moved(
        &sheet.mesh(&all, sides),
        Mat4::from_translation(-middle),
    ));
    let outside: Vec<String> = (s.linked.iter())
        .filter(|(c, m)| ids.contains(m) && !ids.contains(c))
        .map(|(c, _)| c.clone())
        .collect();
    outside.iter().for_each(|c| {
        Arc::make_mut(&mut s.linked).remove(c);
    });
    let mut order = ids.clone();
    order.sort_by_key(|i| !s.linked.contains_key(i));
    for i in &order {
        drop_part(s, i)?;
    }
    let mat = s.alloc_generated(&format!("{new}_card"), mat)?;
    let tris = mesh.indices.len() / 3;
    s.insert(
        &new,
        Object {
            sockets: Arc::default(),
            mesh: mesh.clone(),
            mat,
            position: middle,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        },
    )?;
    intake::grown(s, &new, &mesh);
    if let Some(j) = joint {
        s.rig.bind_rigid(&new, j);
    }
    s.prune_generated()?;
    s.texture_budget()?;
    say(format!(
        "{new} {before} to {tris} triangles, a flat picture of {} parts",
        ids.len()
    ));
    Ok(())
}
