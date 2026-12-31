//! Find the mistakes a careful modeler would see: parts that hang in the air,
//! gaps, flickering faces, buried or lopsided parts, bad texture scale. Each
//! answer names the place and a command that repairs it.
use super::*;
use crate::rays::Tree;
use rayon::prelude::*;

pub(super) mod bare;
pub(super) mod refine;
mod tuck;

pub(super) const HELP: &str = "mistakes [S] [top=10] (floating, loose cable ends, gaps, flicker, poking through cloth, buried, lopsided, uneven, inside out, texture scale. preview=marks shows them)
tuck PARTS in=COVERS [gap=m] [cut=on] (draws what lies below in until none of it shows through its clothes, hood or cover. cut=on takes away the faces nobody can see)
refine S [tris=N] [tol=m] [angle=31] (rounds rings, arches, wires and outlines whose corners show, worst first, real corners stay. Up to 60% more triangles)";
/// Automatic checks after an edit stay below a blink.
const QUICK_PARTS: usize = 300;
const QUICK_TRIS: usize = 120_000;
const MAX_PARTS: usize = 3_000;

#[derive(Clone, Debug)]
pub(crate) struct Mistake {
    /// Larger is worse.
    pub weight: f32,
    pub text: String,
    pub at: Vec3,
    /// The side it shows best from.
    pub normal: Vec3,
    /// Radius worth showing around the spot.
    pub reach: f32,
}

struct Part<'a> {
    id: &'a str,
    draw: &'a Draw,
    lo: Vec3,
    hi: Vec3,
    tree: Tree,
    /// Points spread evenly over the surface: place, normal and area.
    spots: Vec<(Vec3, Vec3, f32)>,
    area: f32,
    /// Below zero when the faces look inward. Zero for open sheets.
    volume: f32,
    open: bool,
}
impl<'a> Part<'a> {
    fn new(id: &'a str, draw: &'a Draw) -> Option<Self> {
        let (lo, hi) = draw.world_bounds()?;
        let tree = Tree::new(std::slice::from_ref(draw)).ok()?;
        let count = draw.mesh.indices.len() / 3;
        let c = (lo + hi) * 0.5;
        let mut area = 0.;
        let mut volume = 0.;
        let mut sizes = Vec::with_capacity(count);
        for i in 0..count {
            let [p, q, r] = draw.tri_world(i);
            let n = (q - p).cross(r - p);
            volume += (p - c).dot((q - c).cross(r - c)) / 6.;
            area += n.length() * 0.5;
            sizes.push(area);
        }
        // Even steps along the summed area, spread inside each triangle by a
        // low-discrepancy pair. No randomness, equal scenes answer equally.
        let n = (count * 2).clamp(96, 512);
        let mut spots = Vec::with_capacity(n);
        for k in 0..n {
            let at = (k as f32 + 0.5) / n as f32 * area;
            let i = sizes.partition_point(|s| *s < at).min(count - 1);
            let [p, q, r] = draw.tri_world(i);
            let (mut u, mut v) = (
                (k as f32 * 0.754_877_7).fract(),
                (k as f32 * 0.569_840_3).fract(),
            );
            if u + v > 1. {
                (u, v) = (1. - u, 1. - v);
            }
            let m = (q - p).cross(r - p).normalize_or(Vec3::Z);
            spots.push((p + (q - p) * u + (r - p) * v, m, area / n as f32));
        }
        let open = surface::audit(&draw.mesh)[0] > 0;
        Some(Self {
            id,
            draw,
            lo,
            hi,
            tree,
            spots,
            area,
            volume: if open { 0. } else { volume },
            open,
        })
    }
    fn size(&self) -> Vec3 {
        self.hi - self.lo
    }
    fn center(&self) -> Vec3 {
        (self.lo + self.hi) * 0.5
    }
    fn tris(&self) -> usize {
        self.draw.mesh.indices.len() / 3
    }
    fn near(&self, o: &Self, by: f32) -> bool {
        self.lo.cmple(o.hi + by).all() && o.lo.cmple(self.hi + by).all()
    }
    /// Inside a closed part, deeper than `by`.
    fn holds(&self, p: Vec3, by: f32) -> bool {
        if self.open || p.cmplt(self.lo).any() || p.cmpgt(self.hi).any() {
            return false;
        }
        self.tree
            .nearest(p, None, f32::INFINITY)
            .is_some_and(|n| n.distance > by && (p - n.point).dot(n.flat) < 0.)
    }
    /// An edge of this part passes through the other.
    fn cuts(&self, o: &Self) -> bool {
        let (lo, hi) = (self.lo.max(o.lo), self.hi.min(o.hi));
        let other = std::slice::from_ref(o.draw);
        let mut left = 4_000;
        for i in 0..self.tris() {
            let t = self.draw.tri_world(i);
            let (a, b) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            if a.cmpgt(hi).any() || b.cmplt(lo).any() {
                continue;
            }
            for k in 0..3 {
                let (p, q) = (t[k], t[(k + 1) % 3]);
                let l = p.distance(q);
                if l > 1e-9 && o.tree.cast(other, p, (q - p) / l, l).is_some() {
                    return true;
                }
            }
            left -= 1;
            if left == 0 {
                break;
            }
        }
        false
    }
    /// Shortest way to another part, from a point here to a point there.
    fn gap(&self, o: &Self, limit: f32) -> Option<(Vec3, Vec3)> {
        let mut best: Option<(f32, Vec3, Vec3)> = None;
        let mut look = |from: &Self, to: &Self, back: bool| {
            let m = &from.draw.mesh.positions;
            let step = (m.len() / 400).max(1);
            let points = m
                .iter()
                .step_by(step)
                .map(|p| from.draw.matrix.transform_point3((*p).into()))
                .chain(from.spots.iter().step_by(4).map(|s| s.0));
            for p in points {
                let l = best.map_or(limit, |b| b.0);
                if let Some(n) = to.tree.nearest(p, None, l) {
                    let pair = if back { (n.point, p) } else { (p, n.point) };
                    best = Some((n.distance, pair.0, pair.1));
                }
            }
        };
        look(self, o, false);
        look(o, self, true);
        best.map(|b| (b.1, b.2))
    }
}

pub(super) fn edit(s: &mut Scene, fields: &[&str], _: &Path) -> Res<bool> {
    match fields {
        ["tuck", rest @ ..] => tuck::tuck(s, rest)?,
        ["refine", rest @ ..] => refine::refine(s, rest)?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn mm(v: f32) -> String {
    if v < 0.0995 {
        format!("{:.3} mm", v * 1e3)
            .replace(".000", "")
            .replace("00 mm", " mm")
    } else {
        format!("{v:.2} m")
    }
}
fn short(v: Vec3) -> String {
    let n = |x: f32| {
        let t = format!("{x:.4}");
        let t = t.trim_end_matches('0').trim_end_matches('.');
        if t == "-0" { "0".into() } else { t.to_owned() }
    };
    format!("{} {} {}", n(v.x), n(v.y), n(v.z))
}
fn root(up: &mut [usize], mut i: usize) -> usize {
    while up[i] != i {
        up[i] = up[up[i]];
        i = up[i];
    }
    i
}

pub(super) fn query(s: &Scene, fields: &[&str]) -> Res<Option<String>> {
    let ["mistakes", rest @ ..] = fields else {
        return Ok(None);
    };
    let (selector, rest) = match rest {
        [f, rest @ ..] if !f.contains('=') => (*f, rest),
        _ => ("*", rest),
    };
    let mut o = crate::parse::Options::parse(rest, &["top"])?;
    let top = o.count("top", 1, 100)?.unwrap_or(10);
    let items = s.selected(selector)?;
    let found = find(&items, &|id| intake::exempt(s, id)[1])?;
    Ok(Some(report(&found, items.len(), top)))
}
pub(crate) fn report(found: &[Mistake], parts: usize, top: usize) -> String {
    if found.is_empty() {
        return format!("mistakes=0 parts={parts}");
    }
    let mut out = format!("mistakes={} parts={parts}", found.len());
    for (i, m) in found.iter().take(top).enumerate() {
        out += &format!("\n{} {}", i + 1, m.text);
    }
    if found.len() > top {
        out += &format!("\n+{} smaller", found.len() - top);
    }
    out
}

impl Scene {
    /// What an edit just broke, in few words. Nothing for scenes too large to
    /// check in a blink and nothing that was wrong before.
    pub(crate) fn new_mistakes(&self, old: &Self) -> Vec<String> {
        let light = |s: &Self| s.objects.len() <= QUICK_PARTS && s.tris <= QUICK_TRIS;
        if !light(self) || !light(old) || self.objects.len() < 2 {
            return vec![];
        }
        if self.changed_parts(old).0.is_empty() {
            return vec![];
        }
        let list =
            |s: &Self| find(&s.items_named(), &|id| intake::exempt(s, id)[1]).unwrap_or_default();
        let known: Vec<_> = list(old).into_iter().map(|m| m.text).collect();
        list(self)
            .into_iter()
            .filter(|m| m.weight >= 0.5 && !known.contains(&m.text))
            .take(3)
            .map(|m| m.text)
            .collect()
    }
    fn items_named(&self) -> Vec<(String, Draw)> {
        self.draws()
    }
    pub(crate) fn mistakes(&self) -> Res<Vec<Mistake>> {
        find(&self.draws(), &|id| intake::exempt(self, id)[1])
    }
}

/// Mirroring turns the faces of a part over without changing how it looks.
fn unmirrored(d: &Draw) -> Draw {
    let mut d = d.clone();
    if d.matrix.determinant() < 0. {
        let mesh = Arc::make_mut(&mut d.mesh);
        for t in mesh.indices.as_chunks_mut::<3>().0 {
            t.swap(1, 2);
        }
    }
    d
}
/// `grown` tells which parts are plants: their pictures and normals follow the
/// crown, not the single leaf.
pub(crate) fn find(items: &[(String, Draw)], grown: &dyn Fn(&str) -> bool) -> Res<Vec<Mistake>> {
    let items: &[(String, Draw)] = &items
        .iter()
        .map(|(id, d)| (id.clone(), unmirrored(d)))
        .collect::<Vec<_>>();
    if items.len() > MAX_PARTS {
        return Err(format!(
            "mistakes checks up to {MAX_PARTS} parts, pass a prefix like wall*"
        ));
    }
    let clear = |d: &Draw| {
        let f = d.mat.finish.as_ref();
        f.is_some_and(|f| f.transmission > 0.3)
    };
    // Mist, smoke and glows hang in the air and pass through everything.
    let air = |d: &Draw| {
        let f = d.mat.finish.as_ref();
        f.is_some_and(|f| f.alpha == crate::Alpha::Blend && f.cutout.is_some())
    };
    let parts: Vec<Part> = items
        .par_iter()
        .filter(|(_, d)| !air(d))
        .filter_map(|(id, d)| Part::new(id, d))
        .collect();
    if parts.is_empty() {
        return Ok(vec![]);
    }
    let lo = parts.iter().fold(Vec3::INFINITY, |a, p| a.min(p.lo));
    let hi = parts.iter().fold(Vec3::NEG_INFINITY, |a, p| a.max(p.hi));
    let extent = (hi - lo).max_element().max(1e-6);
    // Closer than this nobody sees the difference.
    let eps = (extent * 1.5e-4).clamp(1e-5, 0.002);
    let mut out: Vec<Mistake> = vec![];

    // Who touches whom.
    let mut pairs = vec![];
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by(|a, b| parts[*a].lo.x.total_cmp(&parts[*b].lo.x));
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[k + 1..] {
            if parts[j].lo.x > parts[i].hi.x + eps {
                break;
            }
            if parts[i].near(&parts[j], eps) {
                pairs.push((i.min(j), i.max(j)));
            }
        }
    }
    let touching: Vec<bool> = pairs
        .par_iter()
        .map(|&(i, j)| {
            let (a, b) = (&parts[i], &parts[j]);
            a.cuts(b)
                || b.cuts(a)
                || a.gap(b, eps).is_some()
                || a.holds(b.spots[0].0, 0.)
                || b.holds(a.spots[0].0, 0.)
        })
        .collect();
    let ground = lo.z;
    let mut up: Vec<usize> = (0..=parts.len()).collect();
    let earth = parts.len();
    for (i, p) in parts.iter().enumerate() {
        if p.lo.z <= ground + eps.max(0.002 * extent) {
            up[i] = earth;
        }
    }
    for (&(i, j), t) in pairs.iter().zip(&touching) {
        if *t {
            let (a, b) = (root(&mut up, i), root(&mut up, j));
            if a == earth {
                up[b] = a;
            } else {
                up[a] = b;
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..parts.len() {
        let r = root(&mut up, i);
        if r != earth {
            groups.entry(r).or_default().push(i);
        }
    }
    let floating: Vec<Mistake> = groups
        .par_iter()
        .filter_map(|(_, g)| {
            // The smallest way from this group to anything else.
            let mut best: Option<(f32, usize, usize, Vec3, Vec3)> = None;
            let mut far: Vec<(f32, usize, usize)> = g
                .iter()
                .flat_map(|&i| {
                    let p = &parts[i];
                    (0..parts.len())
                        .filter(|j| g.binary_search(j).is_err())
                        .map(move |j| (i, j, p))
                })
                .map(|(i, j, p)| {
                    let o = &parts[j];
                    let d = (o.lo - p.hi).max(p.lo - o.hi).max(Vec3::ZERO).length();
                    (d, i, j)
                })
                .collect();
            far.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (d, i, j) in far.into_iter().take(400) {
                let limit = best.map_or(f32::INFINITY, |b| b.0);
                if d >= limit {
                    break;
                }
                if let Some((p, q)) = parts[i].gap(&parts[j], limit) {
                    best = Some((p.distance(q), i, j, p, q));
                }
            }
            let (d, i, j, p, q) = best?;
            let big = g
                .iter()
                .max_by(|a, b| parts[**a].area.total_cmp(&parts[**b].area))?;
            let name = parts[*big].id;
            let more = if g.len() > 1 {
                format!(" with {} parts", g.len() - 1)
            } else {
                String::new()
            };
            let (lo, hi) = g
                .iter()
                .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |a, &i| {
                    (a.0.min(parts[i].lo), a.1.max(parts[i].hi))
                });
            let own = (hi - lo).length();
            // Wide air around a part may be meant, a small gap never is.
            let meant = d > 0.12 * extent && d > 0.5 * own;
            // A hair further than needed, so the faces do not flicker.
            let by = (q - p) + (q - p).normalize_or_zero() * (0.02 * own).clamp(eps, 0.01);
            let mut text = format!("floating: {name}{more}, {} from {}", mm(d), parts[j].id);
            if parts[i].id != name {
                text += &format!(" at {}", parts[i].id);
            }
            if !meant {
                text += &if g.len() == 1 {
                    format!(". move {name} {}", short(by))
                } else if g.len() < 9 {
                    let all: Vec<_> = g.iter().map(|i| parts[*i].id).collect();
                    format!(". move {} {}", all.join(","), short(by))
                } else {
                    format!(". move the group by {}", short(by))
                };
            }
            // Nobody sees a hair's breadth on a large thing.
            let hair = d < 0.0012 * extent && d < 0.2 * own;
            Some(Mistake {
                weight: if hair {
                    0.3
                } else if meant {
                    0.45
                } else {
                    1.
                },
                text,
                at: (p + q) * 0.5,
                normal: Vec3::ZERO,
                reach: (0.6 * own).max(1.5 * d).min(0.5 * extent),
            })
        })
        .collect();
    out.extend(floating);

    // Faces in the same plane that look the same way.
    let flicker: Vec<Mistake> = pairs
        .par_iter()
        .zip(&touching)
        .filter(|(_, t)| **t)
        .filter_map(|(&(i, j), _)| {
            let (a, b) = if parts[i].area <= parts[j].area {
                (&parts[i], &parts[j])
            } else {
                (&parts[j], &parts[i])
            };
            let same = Arc::ptr_eq(&a.draw.mesh, &b.draw.mesh);
            let plain = |d: &Draw| d.mat.texture.is_none() && !d.mat.maps.active();
            if !same && a.draw.mat.name == b.draw.mat.name && plain(a.draw) && plain(b.draw) {
                return None;
            }
            let tight = (2e-5 * extent).clamp(2e-6, 2e-4);
            let mut hit = 0.;
            let mut mean = Vec3::ZERO;
            let mut spot: Option<(Vec3, Vec3)> = None;
            for (p, n, area) in &a.spots {
                if n.z < -0.99 && p.z < ground + 2. * eps {
                    continue;
                }
                let near = b.tree.nearest(*p, Some(*n), tight);
                if near.is_some_and(|q| q.flat.dot(*n) > 0.9995 && q.distance < tight) {
                    hit += area;
                    mean += *p * *area;
                    spot = spot.or(Some((*p, *n)));
                }
            }
            if hit < 0.012 * a.area || hit < 2e-6 * extent * extent {
                return None;
            }
            let (_, n) = spot?;
            let at = mean / hit;
            // Covered by a third part, nobody can see it.
            let look = at + n * (4. * tight + 1e-5);
            if parts
                .iter()
                .any(|p| p.id != a.id && p.id != b.id && p.holds(look, 0.))
            {
                return None;
            }
            let by = (0.004 * extent).clamp(2e-4, 0.004);
            let fix = if hit > 0.9 * a.area {
                format!("delete {}, it is a copy", a.id)
            } else {
                format!("move {} {}", a.id, short(n * by))
            };
            Some(Mistake {
                weight: 0.75 + (hit / a.area).min(0.2),
                text: format!("flicker: {} and {} share a face plane. {fix}", a.id, b.id),
                at,
                normal: n,
                reach: (hit.sqrt()).clamp(0.03 * extent, 0.4 * extent),
            })
        })
        .collect();
    out.extend(flicker);

    // Parts nobody can see, inside-out parts and bad shading.
    let own: Vec<Mistake> = parts
        .par_iter()
        .enumerate()
        .flat_map_iter(|(i, p)| {
            let mut out = vec![];
            let mut add = |weight: f32, text: String| {
                out.push(Mistake {
                    weight,
                    text,
                    at: p.center(),
                    normal: Vec3::ZERO,
                    reach: 0.6 * p.size().length(),
                })
            };
            if p.volume < 0. {
                add(0.95, format!("inside out: {}. mirror it or rebuild with the other point order", p.id));
            }
            let hosts: Vec<_> = pairs
                .iter()
                .filter_map(|&(a, b)| match i {
                    _ if i == a => Some(b),
                    _ if i == b => Some(a),
                    _ => None,
                })
                .map(|j| &parts[j])
                .filter(|o| !clear(o.draw) && o.volume > 0.)
                .collect();
            let seen = p
                .spots
                .iter()
                .step_by((p.spots.len() / 96).max(1))
                .any(|s| !hosts.iter().any(|h| h.holds(s.0, 0.)));
            if !hosts.is_empty() && !seen {
                add(
                    0.55,
                    format!(
                        "buried: {} sits inside {}, {} triangles nobody sees. delete it or move it out",
                        p.id, hosts[0].id, p.tris()
                    ),
                );
            }
            let m = &p.draw.mesh;
            let side = if p.draw.matrix.determinant() < 0. { -1. } else { 1. };
            let bad = m
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|f| {
                    let [a, b, c] = f.map(|i| Vec3::from(m.positions[i as usize]));
                    let n = (b - a).cross(c - a).normalize_or_zero();
                    let s: Vec3 = f.iter().map(|&i| Vec3::from(m.normals[i as usize])).sum();
                    side * n.dot(s) < -0.3
                })
                .count();
            // Leaves on cards are lit like the crown they belong to.
            if bad * 50 > p.tris() && !p.draw.holed() {
                add(0.7, format!("dark faces: {bad} faces of {} are shaded from behind. shade {} 35", p.id, p.id));
            }
            out
        })
        .collect();
    out.extend(own);
    tuck::poking(&parts, &pairs, &touching, &mut out);
    symmetry(&parts, extent, eps, lo, hi, &mut out);
    feet(&parts, extent, eps, ground, &mut out);
    texture_scale(&parts, &mut out);
    loose_ends(&parts, &pairs, ground, &mut out);
    if ground.abs() > 0.01 * extent && ground.abs() < 0.5 * extent && parts.len() < 200 {
        out.push(Mistake {
            weight: 0.4,
            text: format!(
                "off the ground: the lowest point is at z={}. move * 0 0 {}",
                short(Vec3::X * ground).split(' ').next().unwrap(),
                short(Vec3::X * -ground).split(' ').next().unwrap()
            ),
            at: Vec3::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, ground),
            normal: Vec3::ZERO,
            reach: 0.4 * extent,
        });
    }
    out.retain(|m| {
        let id = m.text.split(' ').find(|w| parts.iter().any(|p| p.id == *w));
        !(m.text.starts_with("stretched") || m.text.starts_with("dark faces"))
            || !id.is_some_and(grown)
    });
    out.sort_by(|a, b| {
        b.weight
            .total_cmp(&a.weight)
            .then_with(|| a.text.cmp(&b.text))
    });
    Ok(out)
}

/// The two ends of a cable: the point farthest along the surface from
/// anywhere, and the one farthest from that. None for a ring.
fn ends(p: &Part) -> Option<([Vec3; 2], f32)> {
    let radius = 2. * p.volume / p.area.max(1e-12);
    if p.open || radius <= 0. || p.area / (std::f32::consts::TAU * radius) < 12. * radius {
        return None;
    }
    let mut ids: HashMap<[u32; 3], u32> = HashMap::new();
    let mut at = vec![];
    let welded: Vec<u32> = p
        .draw
        .mesh
        .positions
        .iter()
        .map(|v| {
            *ids.entry(v.map(|x| (x + 0.).to_bits())).or_insert_with(|| {
                at.push(p.draw.matrix.transform_point3((*v).into()));
                at.len() as u32 - 1
            })
        })
        .collect();
    let mut next = vec![vec![]; at.len()];
    for t in p.draw.mesh.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (welded[t[k] as usize], welded[t[(k + 1) % 3] as usize]);
            next[a as usize].push(b);
            next[b as usize].push(a);
        }
    }
    let farthest = |from: usize| {
        let mut length = vec![f32::INFINITY; at.len()];
        let mut open = std::collections::BinaryHeap::from([(std::cmp::Reverse(0u64), from)]);
        length[from] = 0.;
        let mut last = from;
        while let Some((_, i)) = open.pop() {
            for &j in &next[i] {
                let j = j as usize;
                let l = length[i] + at[i].distance(at[j]);
                if l < length[j] - 1e-7 {
                    length[j] = l;
                    open.push((std::cmp::Reverse((l * 1e6) as u64), j));
                }
            }
        }
        for (i, l) in length.iter().enumerate() {
            if l.is_finite() && *l > length[last] {
                last = i;
            }
        }
        last
    };
    let a = farthest(0);
    let b = farthest(a);
    // An end has the rest of the cable on one side only.
    let cap = |i: usize| {
        let near = at.iter().filter(|q| q.distance(at[i]) < 5. * radius);
        let (sum, n) = near.fold((Vec3::ZERO, 0.), |(s, n), q| (s + *q, n + 1.));
        (sum / n).distance(at[i]) > 1.25 * radius
    };
    (cap(a) && cap(b)).then_some(([at[a], at[b]], radius))
}
/// Cables and hoses that stop in the air.
fn loose_ends(parts: &[Part], pairs: &[(usize, usize)], ground: f32, out: &mut Vec<Mistake>) {
    const NAMES: [&str; 6] = ["cable", "hose", "wire", "cord", "pipe", "lead"];
    let found: Vec<Mistake> = parts
        .par_iter()
        .enumerate()
        .filter(|(_, p)| NAMES.iter().any(|n| p.id.contains(n)))
        .flat_map_iter(|(i, p)| {
            let others: Vec<_> = pairs
                .iter()
                .filter(|&&(a, b)| a == i || b == i)
                .map(|&(a, b)| &parts[a + b - i])
                .collect();
            let (points, radius) = ends(p).unzip();
            let radius = radius.unwrap_or(0.);
            let held = |q: Vec3| {
                q.z - ground < 3. * radius
                    || others.iter().any(|o| {
                        o.holds(q, 0.)
                            || o.tree.nearest(q, None, 1.5 * radius).is_some()
                    })
            };
            let loose = points.into_iter().flatten().filter(|q| !held(*q));
            loose
                .map(|q| Mistake {
                    weight: 0.55,
                    text: format!(
                        "loose end: {} stops in the air at {}. Lead it into a part, or put a plug or fitting there",
                        p.id,
                        short(q)
                    ),
                    at: q,
                    normal: Vec3::ZERO,
                    reach: 12. * radius,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    out.extend(found);
}

fn alike(a: &Part, b: &Part) -> bool {
    a.tris() == b.tris()
        && (a.size() - b.size()).abs().max_element() < 0.03 * a.size().max_element()
}

/// In a model that mirrors left to right, parts that miss their twin a little.
fn symmetry(parts: &[Part], extent: f32, eps: f32, lo: Vec3, hi: Vec3, out: &mut Vec<Mistake>) {
    let mid = (lo.x + hi.x) * 0.5;
    let cx = if mid.abs() < 0.03 * extent { 0. } else { mid };
    let side: Vec<usize> = (0..parts.len())
        .filter(|&i| (parts[i].center().x - cx).abs() > 0.02 * extent)
        .collect();
    if side.len() < 6 || side.len() > 600 {
        return;
    }
    let slack = (4. * eps).max(0.002 * extent);
    let twin = |i: usize| {
        let p = &parts[i];
        let c = p.center();
        let m = Vec3::new(2. * cx - c.x, c.y, c.z);
        side.iter()
            .filter(|&&j| j != i && alike(p, &parts[j]))
            .map(|&j| (parts[j].center() - m, j))
            .min_by(|a, b| a.0.length_squared().total_cmp(&b.0.length_squared()))
    };
    let found: Vec<_> = side.iter().map(|&i| (i, twin(i))).collect();
    let good = found
        .iter()
        .filter(|f| f.1.is_some_and(|t| t.0.length() < slack))
        .count();
    if good * 2 < side.len() {
        return;
    }
    for &(i, t) in &found {
        let Some((d, j)) = t else { continue };
        // Report a pair once and only when both miss each other.
        if d.length() < slack || d.length() > 0.05 * extent || j < i {
            continue;
        }
        if found
            .iter()
            .any(|f| f.0 == j && f.1.is_some_and(|t| t.1 != i))
        {
            continue;
        }
        out.push(Mistake {
            weight: 0.6,
            text: format!(
                "lopsided: {} misses the mirror of {} by {}. move {} {}",
                parts[j].id,
                parts[i].id,
                mm(d.length()),
                parts[j].id,
                short(-d)
            ),
            at: parts[j].center(),
            normal: Vec3::ZERO,
            reach: 0.7 * parts[j].size().length(),
        });
    }
}

/// Equal legs that end at different heights.
fn feet(parts: &[Part], extent: f32, eps: f32, ground: f32, out: &mut Vec<Mistake>) {
    let slack = eps.max(0.002 * extent);
    let stands = |p: &Part| p.lo.z <= ground + slack;
    for p in parts {
        let up = p.lo.z - ground;
        if up <= slack || up > 0.05 * extent {
            continue;
        }
        // The next row of a wall or stack stands on the one below.
        let below = |q: &Part| {
            (q.hi.z - p.lo.z).abs() < 2. * slack
                && (0..2).all(|k| q.lo[k] < p.hi[k] && q.hi[k] > p.lo[k])
        };
        if parts.iter().any(below) {
            continue;
        }
        let same = |q: &&Part| {
            stands(q)
                && q.tris() == p.tris()
                && (q.size() - p.size()).truncate().abs().max_element()
                    < 0.05 * p.size().max_element()
        };
        if parts.iter().filter(same).count() >= 2 {
            out.push(Mistake {
                weight: 0.65,
                text: format!(
                    "uneven: {} ends {} above the ground its twins stand on. move {} 0 0 {:.4}",
                    p.id,
                    mm(up),
                    p.id,
                    -up
                ),
                at: Vec3::new(p.center().x, p.center().y, p.lo.z),
                normal: Vec3::ZERO,
                reach: 0.3 * p.size().length(),
            });
        }
    }
}

/// Pictures that are much coarser or more stretched than on the other parts.
fn texture_scale(parts: &[Part], out: &mut Vec<Mistake>) {
    let mut rates = vec![];
    for p in parts {
        let Some(t) = &p.draw.mat.texture else {
            continue;
        };
        let m = &p.draw.mesh;
        let (w, h) = (t.width as f32, t.height as f32);
        let (mut texels, mut long) = (0f32, 0f32);
        for (i, f) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = p.draw.tri_world(i);
            let [u, v, s] = f.map(|i| glam::Vec2::from(m.uvs[i as usize]) * glam::vec2(w, h));
            let (e, g) = (b - a, c - a);
            let area = e.cross(g).length();
            if area < 1e-14 {
                continue;
            }
            // Largest and smallest texels per meter in any direction.
            let x = e.normalize_or_zero();
            let y = (g - x * g.dot(x)).normalize_or_zero();
            let (ex, gx, gy) = (e.dot(x), g.dot(x), g.dot(y));
            let du = (v - u) / ex;
            let dv = ((s - u) - du * gx) / gy;
            let (aa, bb, ab) = (du.length_squared(), dv.length_squared(), du.dot(dv));
            let mid = (aa + bb) * 0.5;
            let off = (((aa - bb) * 0.5).powi(2) + ab * ab).sqrt();
            texels += (v - u).perp_dot(s - u).abs();
            if mid + off > 16. * (mid - off).max(1e-12) {
                long += area * 0.5;
            }
        }
        let place = |weight: f32, text: String| Mistake {
            weight,
            text,
            at: p.center(),
            normal: Vec3::ZERO,
            reach: 0.6 * p.size().length(),
        };
        // A swatch of one color cannot stretch.
        let swatch = t.width <= 64 && texels < 8. * p.tris() as f32;
        // Water is soft by nature.
        if swatch || p.id.ends_with(".water") {
            continue;
        }
        if long > 0.3 * p.area && !p.draw.holed() {
            out.push(place(
                0.6,
                format!("stretched: the picture on {} is pulled more than 4 times. unwrap {}, or dress it again", p.id, p.id),
            ));
        } else if p.area > 0. {
            rates.push((
                (texels * 0.5 / p.area).sqrt(),
                p.id,
                place(0.5, String::new()),
            ));
        }
    }
    if rates.len() < 3 {
        return;
    }
    rates.sort_by(|a, b| a.0.total_cmp(&b.0));
    let usual = rates[rates.len() / 2].0;
    for (r, id, mut m) in rates {
        // A rock as large as a house is not looked at from a hand's breadth.
        if r * 4. < usual && !(r > 28. && m.reach > 6.) {
            m.text = format!(
                "blurry: {id} has {r:.0} pixels per meter, other parts {usual:.0}. dress {id} with a larger size"
            );
            out.push(m);
        }
    }
}
