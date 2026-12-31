//! Fine sculpted detail, written straight into the maps of the finished
//! model: skin, cracks, seams and hardware without a single extra triangle.
use super::area::{self, Area, along, flip};
use super::canvas::Spot;
use super::noise::{Cells, cells, fbm, noise, scratched, smooth, unit};
use super::*;
use crate::parse::mix32;

/// Name, usual size as a share of the model, depth as a share of the size.
const KINDS: &[(&str, f32, f32)] = &[
    ("scales", 0.04, 0.16),
    ("feathers", 0.09, 0.08),
    ("pebbles", 0.02, 0.25),
    ("hammered", 0.05, 0.08),
    ("studs", 0.06, 0.12),
    ("pores", 0.012, 0.2),
    ("scratches", 0.12, 0.012),
    ("wrinkles", 0.035, 0.16),
    ("cracks", 0.16, 0.04),
    ("veins", 0.16, 0.035),
    ("splits", 0.05, 0.05),
    ("fur", 0.05, 0.1),
    ("patches", 0.12, 0.),
    ("rosettes", 0.12, 0.),
    ("stripes", 0.1, 0.),
    ("bark", 0.06, 0.25),
    ("rock", 0.22, 0.12),
    ("weave", 0.015, 0.2),
    ("plates", 0.16, 0.05),
    ("bands", 0.06, 0.12),
    ("panels", 0.3, 0.007),
    ("groove", 0.012, 0.5),
    ("ridge", 0.02, 0.4),
    ("crease", 0.03, 0.35),
    ("seam", 0.012, 0.35),
    ("stitches", 0.02, 0.18),
    ("rivets", 0.02, 0.28),
    ("scar", 0.03, 0.25),
    ("weld", 0.02, 0.3),
];
const LINES: [&str; 8] = [
    "groove", "ridge", "crease", "seam", "stitches", "rivets", "scar", "weld",
];
pub(super) fn names() -> String {
    KINDS.iter().map(|k| k.0).collect::<Vec<_>>().join("|")
}

/// How large marks are at a place: full size on the trunk, down to `least`
/// on thin limbs.
struct Swell {
    cell: f32,
    grid: Cells<(Vec3, f32)>,
}
impl Swell {
    fn new(canvas: &Canvas, size: f32, least: f32) -> Res<Self> {
        let cell = size * least;
        let key = |p: Vec3| (p / cell).floor().as_ivec3();
        let mut first: Cells<(Vec3, Vec3)> = Cells::default();
        for t in &canvas.spots {
            first.entry(key(t.p)).or_insert((t.p, t.n));
        }
        let (draws, tree) = canvas.scene()?;
        let (lo, hi) = canvas.bounds();
        let extent = (hi - lo).max_element();
        let mut places: Vec<(glam::IVec3, Vec3, f32)> = first
            .into_par_iter()
            .map(|(k, (p, n))| {
                let u = n.any_orthonormal_vector();
                let v = n.cross(u);
                let mut deep = [Vec3::ZERO, u, -u, v, -v].map(|d| {
                    let d = -(n + 0.45 * d).normalize();
                    let hit = tree.cast(draws, p + d * 1e-4 * extent, d, extent);
                    hit.map_or(extent, |h| h.distance)
                });
                deep.sort_by(f32::total_cmp);
                (k, p, deep[2])
            })
            .collect();
        places.sort_by_key(|p| p.0.to_array());
        let mut deep: Vec<f32> = places.iter().map(|p| p.2).collect();
        deep.sort_by(f32::total_cmp);
        let full = deep.get(deep.len() * 9 / 10).map_or(1., |d| d.max(1e-6));
        let grid = places
            .into_iter()
            .map(|(k, p, d)| (k, (p, (d / full).powf(0.8).clamp(least, 1.))));
        let mut swell = Self {
            cell,
            grid: grid.collect(),
        };
        // Sizes change slowly from the trunk to a limb.
        for _ in 0..3 {
            let next: Vec<_> = (swell.grid.par_iter())
                .map(|(k, (p, _))| (*k, (*p, swell.mean(*p, 2))))
                .collect();
            swell.grid = next.into_iter().collect();
        }
        Ok(swell)
    }
    fn mean(&self, p: Vec3, reach: i32) -> f32 {
        let wide = (0.55 * reach as f32 * self.cell).powi(2);
        let (mut sum, mut all) = (0., 0.);
        for k in around((p / self.cell).floor().as_ivec3(), reach) {
            if let Some((q, v)) = self.grid.get(&k) {
                let w = (-q.distance_squared(p) / wide).exp();
                sum += w * v;
                all += w;
            }
        }
        if all > 1e-6 { sum / all } else { 1. }
    }
}

/// Places spread over the surface at an even distance.
struct Seeds {
    swell: Option<Swell>,
    at: Vec<Seed>,
    cell: f32,
    grid: Cells<Vec<u32>>,
}
struct Seed {
    p: Vec3,
    n: Vec3,
    /// Along the flow and across it.
    v: Vec3,
    u: Vec3,
    id: f32,
    /// What the surface has at the root.
    color: Vec3,
    /// Size here as a share of the full one.
    share: f32,
}
impl Seeds {
    fn new(
        canvas: &Canvas,
        size: f32,
        (gap, reach): (f32, f32),
        area: &Area,
        seed: u32,
        swell: Option<Swell>,
    ) -> Res<Self> {
        let share = |p: Vec3| swell.as_ref().map_or(1., |s| s.mean(p, 1));
        let flow = area.flow;
        let cell = gap;
        let key = |p: Vec3| (p / cell).floor().as_ivec3();
        let mut grid: Cells<Vec<u32>> = Cells::default();
        let mut at: Vec<(Vec3, Vec3, f32)> = vec![];
        // Visit texels in a scattered but fixed order and keep the free ones.
        let spots: Vec<&Spot> = (canvas.spots.par_iter())
            .filter(|s| area.share(s) > 0.003)
            .collect();
        let n = spots.len().max(1);
        let stride = {
            let mut s = (n as f64 * 0.618_034) as usize | 1;
            while gcd(s, n) != 1 {
                s += 2;
            }
            s
        };
        let room = n as f32 * canvas.texel * canvas.texel;
        let most = room / (gap * gap);
        if most > 400_000. {
            return Err(format!(
                "about {most:.0} of these fit, use size={:.4} or larger, or limit the place with at= and radius=",
                (room / 300_000.).sqrt() * size / gap
            ));
        }
        let mut i = mix32(seed) as usize % n;
        for _ in 0..spots.len() {
            let s = spots[i];
            i = (i + stride) % n;
            let k = key(s.p);
            let own = gap * share(s.p);
            // Most places are taken by a neighbor in the same cell.
            let free = around(k, 0).chain(around(k, 1)).all(|c| {
                grid.get(&c).is_none_or(|l| {
                    l.iter().all(|&j| {
                        let (q, m, far) = at[j as usize];
                        q.distance_squared(s.p) >= (0.5 * (far + own)).powi(2) || m.dot(s.n) < -0.2
                    })
                })
            });
            if free {
                grid.entry(k).or_default().push(at.len() as u32);
                at.push((s.p, s.n, own));
                if at.len() > 400_000 {
                    return Err("too many of these fit, use a larger size".into());
                }
            }
        }
        // Push neighbors apart a few times, then the rows look grown.
        let tree = canvas.tree()?;
        for _ in 0..4 {
            let next: Vec<(Vec3, Vec3, f32)> = at
                .par_iter()
                .enumerate()
                .map(|(i, &(p, n, own))| {
                    let mut push = Vec3::ZERO;
                    for c in around(key(p), 2) {
                        for &j in grid.get(&c).into_iter().flatten() {
                            let (q, m, far) = at[j as usize];
                            let gap = 0.5 * (own + far);
                            let d = p - q;
                            let l = d.length();
                            if j as usize != i && l < 1.7 * gap && m.dot(n) > 0. {
                                push += d / l.max(1e-9) * (1.7 * gap - l);
                            }
                        }
                    }
                    push -= n * push.dot(n);
                    let step = (push * 0.18).clamp_length_max(0.3 * own);
                    match tree.nearest(p + step, Some(n), own) {
                        Some(hit) => (hit.point, hit.flat.lerp(n, 0.3).normalize_or(n), own),
                        None => (p, n, own),
                    }
                })
                .collect();
            at = next;
            grid.clear();
            for (i, a) in at.iter().enumerate() {
                grid.entry(key(a.0)).or_default().push(i as u32);
            }
        }
        let fine = (0.3 * gap).max(2.5 * canvas.texel);
        let spot = |p: Vec3| (p / fine).floor().as_ivec3();
        let mut colors: Cells<Vec3> = Cells::default();
        for t in &canvas.spots {
            colors.entry(spot(t.p)).or_insert(t.color);
        }
        // Look up with cells as wide as the marks reach.
        let cell = reach;
        let mut grid: Cells<Vec<u32>> = Cells::default();
        let at: Vec<Seed> = at
            .into_iter()
            .enumerate()
            .map(|(i, (p, n, own))| {
                grid.entry((p / cell).floor().as_ivec3())
                    .or_default()
                    .push(i as u32);
                let v = along(flow, n);
                let root = spot(p - v * 0.4 * own);
                let color = around(root, 0)
                    .chain(around(root, 1))
                    .find_map(|k| colors.get(&k));
                Seed {
                    color: color.copied().unwrap_or(Vec3::ONE),
                    p,
                    n,
                    v,
                    u: n.cross(v),
                    id: unit(mix32(i as u32 ^ seed.wrapping_mul(0x9e37_79b9))),
                    share: own / gap,
                }
            })
            .collect();
        Ok(Self {
            swell,
            at,
            cell,
            grid,
        })
    }
    fn near(&self, p: Vec3) -> impl Iterator<Item = &Seed> {
        around((p / self.cell).floor().as_ivec3(), 1)
            .filter_map(|c| self.grid.get(&c))
            .flatten()
            .map(|&i| &self.at[i as usize])
    }
}
fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}
fn around(k: glam::IVec3, r: i32) -> impl Iterator<Item = glam::IVec3> {
    (-r..=r).flat_map(move |x| {
        (-r..=r).flat_map(move |y| (-r..=r).map(move |z| k + glam::ivec3(x, y, z)))
    })
}

struct Etch<'a> {
    kind: &'a str,
    size: f32,
    depth: f32,
    width: f32,
    seed: u32,
    area: Area,
    seeds: Option<Seeds>,
    climb: Option<stripes::Climb>,
    gap: f32,
    texel: f32,
    stamps: Option<crate::scene::nature::fur::Stamps>,
}
/// Height in meters and a tone from -1 in the cavities to 1 on the tops.
type Relief = (f32, f32);

impl Etch<'_> {
    /// `long` is the way the grain of this part runs.
    fn at(&self, p: Vec3, n: Vec3, long: Vec3) -> Relief {
        let (s, d) = (self.size, self.depth);
        let q = p / s;
        if let Some(seeds) = &self.seeds {
            return self.scattered(seeds, p, n).0;
        }
        if LINES.contains(&self.kind) {
            return self.lined(p, n);
        }
        if let Some(climb) = &self.climb {
            // They wander, swell and here and there run out in a point.
            let wave = 0.2 * fbm(q * 0.35, 3, self.seed) + 0.05 * fbm(q * 2.1, 2, self.seed ^ 3);
            let u = climb.at(p, n) / s + wave;
            let f = (u.rem_euclid(1.) - 0.5).abs() * 2.;
            let own = 0.32 * fbm(q * vec3(0.8, 0.8, 0.8) + 7., 2, self.seed ^ 5);
            let dark = (1. - self.gap / s + own).clamp(0., 0.94);
            let soft = 2. * (0.03 * s).max(0.7 * self.texel) / s;
            let k = smooth(-soft, soft, dark - f) * smooth(0.02, 0.14, dark);
            return (d * k, k);
        }
        match self.kind {
            "scratches" => {
                let unit = s / 17.;
                let much = (0.5 * s / self.gap).clamp(0.02, 1.);
                let wide = self.width / (0.01 * s);
                let k = scratched(p / unit, n, [self.texel / unit, wide], much, self.seed);
                (-d * k, -0.9 * k)
            }
            "wrinkles" => {
                let warp = 0.55 * noise(q * 0.55, self.seed) + 0.18 * noise(q * 1.7, self.seed ^ 5);
                let dir = if self.area.flow == Vec3::ZERO {
                    vec3(0., 0.35, 0.94)
                } else {
                    self.area.flow
                };
                let x = (q.dot(dir) + warp).rem_euclid(1.);
                let v = (2. * (x - 0.5).abs()).powf(0.55);
                // Folds fade in and out instead of running all around.
                let k = smooth(-0.45, 0.25, noise(q * 0.4 + 7.3, self.seed ^ 9));
                (d * (v - 1.) * k, (v * 1.6 - 1.) * k)
            }
            "cracks" => {
                let warp = vec3(
                    noise(q * 2.3, self.seed),
                    noise(q * 2.3 + 11., self.seed),
                    noise(q * 2.3 + 23., self.seed),
                ) * 0.16;
                let big = cells(q + warp, self.seed);
                let w = 0.035 * (1. + 0.8 * noise(q * 3.1, self.seed ^ 3));
                let small = cells(q * 2.7 + warp * 2., self.seed ^ 17);
                let part = smooth(-0.2, 0.35, noise(q * 0.8 + 3., self.seed ^ 21));
                let a = 1. - smooth(0.2 * w, w, big.edge);
                let b = (1. - smooth(0.1 * w, 1.3 * w, small.edge)) * 0.45 * part;
                let k = a.max(b);
                (-d * k, -k)
            }
            "splits" => {
                let r = q - long * (q.dot(long) * 0.94);
                let wave = vec3(0.12, 0.12, 0.12) * noise(q * 0.5, self.seed ^ 3);
                let v = noise(r + wave, self.seed).abs();
                let part = smooth(0., 0.35, noise(r * 0.7 + 5., self.seed ^ 9));
                // End grain shows no long splits.
                let k = (1. - smooth(0.008, 0.07, v)) * part * (1. - n.dot(long).abs());
                (-d * k, -k)
            }
            "bands" => {
                // Belly plates of a reptile: each laps over the next one.
                let dir = if self.area.flow == Vec3::ZERO {
                    long
                } else {
                    self.area.flow
                };
                let x = (q.dot(dir) + 0.05 * noise(q * 0.8, self.seed)).rem_euclid(1.);
                let k = smooth(0., 0.14, x) * smooth(0., 0.05, 1. - x);
                (d * k * (1. - 0.45 * x), 2. * k - 1.)
            }
            "plates" => {
                let c = self.plate(q);
                let k = smooth(0.012, 0.09, c.edge);
                let tilt = 0.25 * (c.id - 0.5);
                (d * (k + tilt * k), k * 2. - 1. + tilt)
            }
            "veins" => {
                let warp = vec3(
                    noise(q * 1.9, self.seed),
                    noise(q * 1.9 + 5., self.seed),
                    noise(q * 1.9 + 9., self.seed),
                ) * 0.22;
                let c = cells(q + warp, self.seed);
                let w = 0.05 * (1.2 + noise(q * 1.3, self.seed ^ 4));
                let part = smooth(-0.25, 0.3, noise(q * 0.7, self.seed ^ 8));
                let k = (1. - smooth(0., w, c.edge)).powf(0.7) * part;
                (d * k, 0.35 * k)
            }
            "bark" => {
                let up = if self.area.flow == Vec3::ZERO {
                    Vec3::Z
                } else {
                    self.area.flow
                };
                let r = q - up * (q.dot(up) * 0.78);
                let warp = 0.35 * fbm(q * 0.7, 2, self.seed ^ 3);
                let c = cells(r + warp, self.seed);
                let k = smooth(0.015, 0.28, c.edge);
                let f = 0.22 * fbm(q * 3., 3, self.seed ^ 5);
                (d * (k + f), 1.7 * k - 1. + f)
            }
            "rock" => {
                let a = fbm(q, 5, self.seed);
                let ridge = 1. - fbm(q * 1.6 + 4., 3, self.seed ^ 5).abs() * 2.2;
                let c = cells(q * 1.3 + 0.2 * a, self.seed ^ 9);
                // Cracks run a while and close again.
                let open = smooth(0.12, 0.5, fbm(q * 0.8 + 9., 2, self.seed ^ 13));
                let split = open * (1. - smooth(0., 0.012 + 0.03 * open, c.edge));
                let v = 0.65 * a + 0.4 * ridge - 0.5 * split;
                (d * v, (v * 1.3).clamp(-1., 1.))
            }
            "weave" => self.planar(p, n, |u, v| {
                let (iu, iv) = (u.floor(), v.floor());
                let (fu, fv) = (u - iu, v - iv);
                let over = (iu + iv).rem_euclid(2.) < 1.;
                let (a, b) = if over { (fu, fv) } else { (fv, fu) };
                let round = (1. - (2. * a - 1.).powi(2)).max(0.).sqrt();
                let arch = 0.55 + 0.45 * (std::f32::consts::PI * b).sin();
                (round * arch, round * arch * 2. - 1.)
            }),
            "panels" => self.planar(p, n, |u, v| {
                // Split a square a few times at uneven places.
                let id = vec3(u.floor(), v.floor(), 0.);
                let (mut lo, mut hi) = (glam::Vec2::ZERO, glam::Vec2::ONE);
                let f = glam::vec2(u - id.x, v - id.y);
                let mut h = mix32(
                    (id.x as i32 as u32).wrapping_mul(73_856_093)
                        ^ (id.y as i32 as u32).wrapping_mul(19_349_663)
                        ^ self.seed,
                );
                for _ in 0..3 {
                    h = mix32(h);
                    let k = usize::from((hi - lo).y > (hi - lo).x);
                    if unit(h) < 0.33 {
                        break;
                    }
                    h = mix32(h);
                    let cut = lo[k] + (hi[k] - lo[k]) * (0.3 + 0.4 * unit(h));
                    if f[k] < cut {
                        hi[k] = cut;
                    } else {
                        lo[k] = cut;
                        h ^= 0x55aa;
                    }
                }
                let near = (f - lo).min(hi - f) * s;
                let w = self.width;
                let k = 1. - smooth(0.3 * w, 0.7 * w, near.min_element());
                let lift = 0.35 * (unit(mix32(h ^ 77)) - 0.5) * (1. - k);
                // Screws sit in the corners of plates with room for them.
                let head = (1.5 * w).max(1.8 * self.texel);
                let room = ((hi - lo) * s).min_element() > 16. * head;
                let d = (near - 3.2 * head).length() / head;
                if room && unit(mix32(h ^ 91)) < 0.7 && d < 1.5 {
                    let top = 1. - smooth(0.8, 1., d);
                    let ring = 1. - smooth(0.1, 0.4, (d - 1.15).abs());
                    return (
                        lift + 0.6 * top - 0.4 * ring,
                        lift + 0.35 * top - 0.7 * ring,
                    );
                }
                (lift - k, lift - k)
            }),
            _ => (0., 0.),
        }
    }
    /// A pattern drawn on the three planes, mixed where the surface turns.
    fn planar(&self, p: Vec3, n: Vec3, f: impl Fn(f32, f32) -> Relief) -> Relief {
        let q = p / self.size;
        let mut w = n.abs().powf(10.);
        w /= w.element_sum();
        let mut out = (0., 0.);
        for (k, (u, v)) in [(q.y, q.z), (q.x, q.z), (q.x, q.y)].into_iter().enumerate() {
            if w[k] > 0.01 {
                let r = f(u, v);
                out.0 += r.0 * w[k] * self.depth;
                out.1 += r.1 * w[k];
            }
        }
        out
    }
    fn plate(&self, q: Vec3) -> super::noise::Cell {
        let warp = vec3(
            noise(q * 1.7, self.seed),
            noise(q * 1.7 + 9., self.seed),
            0.,
        );
        cells(q + warp * 0.1, self.seed)
    }
    /// A number from 0 to 1 of the scale, stone or plate at this place.
    fn mark(&self, p: Vec3, n: Vec3) -> f32 {
        match &self.seeds {
            Some(_) if self.stamps.is_some() => 0.5,
            Some(seeds) => self.scattered(seeds, p, n).1,
            None if self.kind == "plates" => self.plate(p / self.size).id,
            None => 0.5,
        }
    }
    /// The tufts over a place from the top down, with the share each has.
    fn tufts(&self, seeds: &Seeds, p: Vec3, n: Vec3, mut f: impl FnMut(f32, &Seed, f32, [f32; 3])) {
        let mut list: Vec<(f32, f32, &Seed)> = seeds
            .near(p)
            .filter(|c| c.n.dot(n) > 0.2)
            .filter_map(|c| {
                let r = (p - c.p) / self.size;
                let (x, y) = (r.dot(c.u) / 0.52, r.dot(c.v) + 0.5);
                (x.abs() < 1. && y > 0. && y < 1.).then_some((y, x, c))
            })
            .collect();
        // Tips lie over the next roots.
        list.sort_by(|a, b| (b.0 + 0.3 * b.2.id).total_cmp(&(a.0 + 0.3 * a.2.id)));
        let mut left = 1.;
        for (y, x, c) in list {
            let dot = self.stamps.as_ref().unwrap().at(c.id, x, y);
            let k = left * dot[2];
            f(k, c, y, dot);
            left -= k;
            if left < 0.03 {
                break;
            }
        }
    }
    /// Height, tone and color of the hair over a place.
    fn hairs(&self, seeds: &Seeds, p: Vec3, n: Vec3, skin: Vec3) -> (f32, f32, Vec3) {
        let (mut h, mut tone, mut left, mut color) = (0., 0., 1f32, Vec3::ZERO);
        self.tufts(seeds, p, n, |k, c, y, [t, up, _]| {
            h += k * (up * 14. + 0.35 * y + 0.2 * c.id);
            tone += k * ((t - 0.86) * 4. + 0.7 * (y - 0.45) + 0.5 * (c.id - 0.5));
            // Every hair has the color of its root, so markings end in hair.
            color += c.color * k;
            left -= k;
        });
        (self.depth * h, tone - left, color + skin * left)
    }
    fn scattered(&self, seeds: &Seeds, p: Vec3, n: Vec3) -> (Relief, f32) {
        let here = seeds.swell.as_ref().map_or(1., |s| s.mean(p, 1));
        let (s, d) = (self.size * here, self.depth * here);
        let local = |c: &Seed| {
            let r = (p - c.p) / (self.size * c.share);
            glam::vec2(r.dot(c.u), r.dot(c.v))
        };
        let sides = seeds.near(p).filter(|c| c.n.dot(n) > 0.2);
        match self.kind {
            "scales" | "feathers" => {
                let feather = self.kind == "feathers";
                // The upstream plate lies on top of those behind it.
                let mut best: Option<(f32, Relief, f32)> = None;
                for c in sides {
                    let q = local(c);
                    let (wide, long, start) = if feather {
                        (0.62, 1.5, -0.5)
                    } else {
                        (0.72, 1.12, -0.55)
                    };
                    let t = (q.y - start) / long;
                    if !(0. ..=1.).contains(&t) {
                        continue;
                    }
                    // Round shoulders, then a tip.
                    let half = wide
                        * if t < 0.45 {
                            1.
                        } else {
                            let k = (t - 0.45) / 0.55;
                            (1. - k * k).max(0.).sqrt()
                        };
                    let x = q.x.abs() / half.max(1e-4);
                    if x >= 1. {
                        continue;
                    }
                    let rim = smooth(0., 0.16, (1. - x).min((1. - t) * 1.6));
                    let mut h = (0.25 + 0.75 * t) * (0.55 + 0.45 * rim) + 0.18 * (1. - x * x);
                    let mut tone = 0.9 * rim - 0.45 + 0.35 * (c.id - 0.5);
                    if feather {
                        let shaft = 1. - smooth(0.02, 0.07, q.x.abs());
                        let barb = ((q.y - 0.9 * q.x.abs()) * 34.).sin() * 0.05;
                        h += 0.25 * shaft + barb;
                        tone += 0.3 * shaft + 2. * barb;
                    } else {
                        // A keel gives every scale a highlight.
                        h += 0.14 * (1. - smooth(0., 0.35, q.x.abs())) * t;
                    }
                    if best.is_none_or(|b| q.y > b.0) {
                        best = Some((q.y, (d * h, tone), c.id));
                    }
                }
                best.map_or(((0., -0.9), 0.5), |b| (b.1, b.2))
            }
            "pebbles" => {
                let (mut a, mut b) = (f32::MAX, f32::MAX);
                let mut id = 0.;
                for c in sides {
                    let l = c.p.distance(p) / s * (0.9 + 0.25 * c.id);
                    if l < a {
                        (b, a, id) = (a, l, c.id);
                    } else {
                        b = b.min(l);
                    }
                }
                let e = ((b - a) * 0.5).min(0.6);
                let k = smooth(0., 0.34, e);
                let h = d * k.sqrt() * (0.8 + 0.4 * id);
                ((h, 1.6 * k - 1. + 0.4 * (id - 0.5)), id)
            }
            // Fields of a hide or a dried lake bed, with even lines between.
            "patches" | "rosettes" => {
                let q = p / self.size;
                let bend = |k: u32| {
                    fbm(q * 2.6, 3, self.seed ^ k) * 0.1 + fbm(q * 11., 2, self.seed ^ k) * 0.02
                };
                let p = p + vec3(bend(61), bend(62), bend(63)) * s;
                let all: Vec<&Seed> = sides
                    .filter(|c| c.p.distance_squared(p) < (2.4 * s).powi(2))
                    .collect();
                let far = |c: &Seed| c.p.distance_squared(p) - 0.3 * c.id * s * s;
                let Some(me) = all.iter().min_by(|a, b| far(a).total_cmp(&far(b))) else {
                    return ((0., 0.), 0.5);
                };
                // Where two edges meet they share the distance, so corners
                // come out round.
                let round = 0.055 * s;
                let rim = -round
                    * (all.iter())
                        .filter(|c| c.p != me.p)
                        .map(|c| (far(c) - far(me)) / (2. * c.p.distance(me.p)))
                        .map(|r| (-r / round).exp())
                        .sum::<f32>()
                        .max(1e-30)
                        .ln();
                let soft = (0.12 * self.gap).max(0.7 * self.texel);
                let gap = here * self.gap * (0.42 + 0.35 * fbm(q * 1.3, 2, self.seed ^ 64));
                let k = smooth(-soft, soft, rim - gap);
                if self.kind == "rosettes" {
                    // A broken ring around a paler middle.
                    let wide = here * self.gap * (0.62 + 0.5 * fbm(q * 5., 2, self.seed ^ 65));
                    let ring = 1. - smooth(-soft, soft, rim - gap - wide);
                    let open = smooth(-0.32, -0.2, fbm(q * 3.4 + 9., 2, self.seed ^ 66));
                    let k = k * (ring * open).max(0.22);
                    return ((d * k, k), me.id);
                }
                // The middle of a field is a little deeper in color.
                let k = k * (1. - 0.3 * smooth(0., 0.3 * s, rim - gap));
                ((d * k, k), me.id)
            }
            "hammered" => {
                let mut h = 0f32;
                for c in sides {
                    let r = 0.75 + 0.35 * c.id;
                    let l = c.p.distance(p) / s / r;
                    if l < 1. {
                        h = h.min(-(1. - l * l) * (0.6 + 0.4 * c.id));
                    }
                }
                ((d * h, 0.4 + h), 0.5)
            }
            "pores" => {
                let mut h = 0f32;
                for c in sides.filter(|c| c.id > 0.25) {
                    let l = c.p.distance(p) / s / (0.18 + 0.22 * c.id);
                    if l < 1. {
                        h = h.max((1. - l * l).powi(2) * (0.4 + 0.6 * c.id));
                    }
                }
                ((-d * h, -h), 0.5)
            }
            "studs" => {
                let l = sides.map(|c| c.p.distance(p)).fold(f32::INFINITY, f32::min);
                (dome(l, self.width, d), 0.5)
            }
            _ => {
                // Scratches: straight, thin, any direction, uneven depth.
                let mut h = 0f32;
                for c in sides {
                    let q = local(c);
                    let turn = (c.id * 7.).fract() * std::f32::consts::PI;
                    let (sn, cs) = turn.sin_cos();
                    let (x, y) = (q.x * cs + q.y * sn, q.y * cs - q.x * sn);
                    let long = 0.25 + 0.75 * (c.id * 13.).fract();
                    let k = 1. - (x / long).abs();
                    let w = self.width / s * (0.4 + 0.8 * (c.id * 29.).fract());
                    let y = y + 0.12 * x * x;
                    if k > 0. && y.abs() < w {
                        h = h.max((1. - y.abs() / w) * smooth(0., 0.3, k));
                    }
                }
                ((-d * h, -0.8 * h), 0.5)
            }
        }
    }
    fn lined(&self, p: Vec3, n: Vec3) -> Relief {
        let (w, d) = (self.width, self.depth);
        let Some([off, along, total]) = self.area.line(p, n, 3. * w) else {
            return (0., 0.);
        };
        let x = off / w;
        let long = if self.area.ring.is_none() { total } else { 0. };
        // A whole number of marks fits the line.
        let fit = |step: f32| total / (total / step).round().max(1.);
        // Strokes of a hand thin out at both ends, seams do not.
        let taper = if long > 0. && matches!(self.kind, "crease" | "scar") {
            let e = along.min(long - along) / (0.3 * long).max(1e-6);
            smooth(0., 1., e)
        } else {
            1.
        };
        let ends = if long > 0. {
            f32::from(along > 0.2 * w && along < long - 0.2 * w)
        } else {
            1.
        };
        let a = x.abs();
        match self.kind {
            "groove" => {
                let k = 1. - smooth(0.3, 0.55, a);
                (-d * k, -k)
            }
            "ridge" => {
                let k = (1. - (a * 1.6).powi(2)).max(0.).sqrt();
                (d * k, 0.5 * k)
            }
            "crease" => {
                let k = (1. - (a / taper.max(0.05)).min(1.)).powf(1.6) * taper;
                // Skin bulges beside a fold.
                let lip = (-((a - 1.05) * 2.4).powi(2)).exp() * 0.35 * taper;
                (d * (lip - k), lip - k)
            }
            "seam" => {
                let k = 1. - smooth(0.1, 0.35, a);
                let lip = (-((a - 0.75) * 3.).powi(2)).exp() * 0.5;
                (d * (lip - k), 0.6 * lip - k)
            }
            "weld" => {
                let bead = (along / fit(0.55 * w)).fract() - 0.5;
                let curve = (x * 1.7).powi(2);
                let k = (1. - curve).max(0.).sqrt()
                    * (0.78 + 0.22 * (1. - (2. * bead + curve * 0.4).powi(2)));
                let foot = (-((x.abs() - 0.68) * 5.).powi(2)).exp();
                (d * k, 0.6 * k - 0.6 * foot)
            }
            "stitches" => {
                // Thread over the seam, each stitch sinks at its ends.
                let step = fit(1.6 * w);
                let t = (along / step).rem_euclid(1.) - 0.5;
                let r = glam::vec2(x * 2.6, (t.abs() - 0.22).max(0.) * step / w * 2.6).length();
                let k = (1. - r * r).max(0.).sqrt();
                let pull = 0.45 * (-(x * 1.4).powi(2)).exp() * (1. - k);
                (d * ends * (k - pull), ends * (1.4 * k - 1.2 * pull))
            }
            "rivets" => {
                let step = fit(self.gap);
                let t = ((along / step).rem_euclid(1.) - 0.5) * step;
                let r = dome(glam::vec2(off, t).length(), 0.5 * w, d);
                (r.0 * ends, r.1 * ends)
            }
            _ => {
                // Scar: a raised welt with a pale sunken line and pulled edges.
                let wob = 0.25 * noise(p / (1.5 * w), self.seed);
                let a = (x + wob).abs() / taper.max(0.05);
                let welt = (-(a * 1.5).powi(2)).exp() * taper;
                let cut = (1. - smooth(0., 0.28, a)) * taper;
                (d * (welt - 1.2 * cut), 0.5 * welt - 0.9 * cut)
            }
        }
    }
}
/// A round head that meets the surface in a small shadow line.
fn dome(l: f32, r: f32, d: f32) -> Relief {
    let x = l / r;
    if x < 1. {
        let k = (1. - x * x).sqrt();
        (d * (0.25 + 0.75 * k), 0.4 + 0.3 * k)
    } else {
        let k = 1. - smooth(1., 1.35, x);
        (-0.12 * d * k, -0.9 * k)
    }
}

pub(super) fn run(s: &mut Scene, selector: &str, kind: &str, rest: &[&str]) -> Res<String> {
    let mut size = 0.;
    let told = canvas::book(s, selector, looks::size(rest)?, |s, mut canvas| {
        let ways = match kind {
            "stripes" => stripes::Way::all(s, &canvas),
            _ => vec![],
        };
        let done = apply(&mut canvas, kind, rest, &ways)?;
        size = done.0;
        // A line may miss a page altogether.
        if !done.1 {
            return Ok(None);
        }
        canvas.store(s, "etch").map(Some)
    })?;
    if told.is_empty() {
        return Err(format!(
            "etch {kind} touches nothing of {selector:.40} there"
        ));
    }
    let asked = ["size=", "width="].iter().find_map(|k| {
        let v = rest.iter().find_map(|r| r.strip_prefix(k))?;
        v.parse::<f32>().ok()
    });
    let finer = asked.is_some_and(|a| a < 0.99 * size) && size > 0.;
    let why = if finer {
        " (the picture holds no finer marks, res=2048 may)"
    } else {
        ""
    };
    Ok(format!("etch {kind} {size:.4} m{why}, {told}"))
}
/// Carve into an open canvas. Returns the size of the marks and whether any
/// texel changed.
pub(super) fn apply(
    canvas: &mut Canvas,
    kind: &str,
    rest: &[&str],
    ways: &[stripes::Way],
) -> Res<(f32, bool)> {
    let &(kind, share, deep) = KINDS
        .iter()
        .find(|k| k.0 == kind)
        .ok_or_else(|| format!("etch S {}", names()))?;
    let mut keys = vec![
        "size", "depth", "width", "gap", "seed", "res", "shade", "vary", "tint", "glow", "amount",
    ];
    keys.extend(area::AREA);
    let mut o = crate::parse::Options::parse(rest, &keys)?;
    let area = Area::read(&mut o, canvas)?;
    let line = LINES.contains(&kind);
    if line && area.path.is_empty() && area.ring.is_none() {
        return Err(format!(
            "etch {kind} follows path=x,y,z/x,y,z/.. or ring=z:HEIGHT"
        ));
    }
    let (lo, hi) = canvas.bounds();
    let extent = (hi - lo).max_element();
    // size=BIG:SMALL is large on the trunk and small on thin limbs.
    let (size, small) = match o.take("size") {
        None => (None, None),
        Some(v) => {
            let (a, b) = v.split_once(':').map_or((v, None), |(a, b)| (a, Some(b)));
            let read = |v: &str| {
                let n = crate::parse::number(v, "size")?;
                if (1e-5..=1e3).contains(&n) {
                    Ok(n)
                } else {
                    Err("size is 0.00001..1000 m, or BIG:SMALL".to_string())
                }
            };
            (Some(read(a)?), b.map(read).transpose()?)
        }
    };
    let width = o.number("width", 1e-5, 1e3)?;
    let gap = o.number("gap", 1e-5, 1e3)?;
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let shade = o.number("shade", 0., 1.)?.unwrap_or(match kind {
        "fur" => 0.8,
        "patches" | "rosettes" | "stripes" => 0.,
        _ => 0.5,
    });
    let amount = o.number("amount", 0., 1.)?.unwrap_or(1.);
    let single = matches!(
        kind,
        "scales" | "feathers" | "pebbles" | "plates" | "patches" | "rosettes"
    );
    let vary = o.number("vary", 0., 1.)?.unwrap_or(f32::from(single) * 0.5);
    let color = |v: Option<&str>| -> Res<Option<Vec3>> {
        v.map(|v| crate::parse::hex_linear(v).map(Vec3::from))
            .transpose()
    };
    let tint = color(o.take("tint"))?;
    let glow = color(o.take("glow"))?;
    let size = if line { width.or(size) } else { size }.unwrap_or(share * extent);
    // The picture holds no marks below two texels, so finer ones grow to that.
    let least = 2.05 * canvas.texel;
    let grown = size < least && !matches!(kind, "scratches" | "panels");
    let size = if grown { least } else { size };
    let width = width.map(|w| if grown { w.max(least) } else { w });
    let depth = o.number("depth", -1e3, 1e3)?.unwrap_or(deep * size);
    let width = width.unwrap_or(match kind {
        "studs" => 0.22 * size,
        "scratches" => 0.01 * size,
        "panels" => (0.011 * size).max(1.6 * canvas.texel),
        _ => size,
    });
    let seeds = match kind {
        "scales" => Some((0.8 * size, 1.25 * size)),
        "feathers" => Some((0.72 * size, 1.6 * size)),
        "pebbles" | "patches" | "rosettes" => Some((0.8 * size, 1.9 * size)),
        "fur" => Some((0.24 * size, 0.75 * size)),
        "hammered" => Some((0.7 * size, 1.15 * size)),
        "pores" => Some((0.55 * size, 0.6 * size)),
        "studs" => Some((gap.unwrap_or(size), gap.unwrap_or(size).max(1.4 * width))),
        _ => None,
    }
    .map(|far| {
        let least = small.map(|s| (s.max(least) / size).clamp(0.05, 1.));
        let swell = least.filter(|l| *l < 0.98);
        let swell = swell.map(|l| Swell::new(canvas, size, l)).transpose()?;
        Seeds::new(canvas, size, far, &area, seed, swell)
    })
    .transpose()?;
    let etch = Etch {
        kind,
        size,
        depth,
        width,
        seed,
        seeds,
        climb: (kind == "stripes").then(|| stripes::Climb::new(canvas, ways, size)),
        gap: gap.unwrap_or(match kind {
            "scratches" => size,
            "patches" => 0.13 * size,
            "rosettes" => 0.3 * size,
            "stripes" => 0.5 * size,
            _ => 3.2 * width,
        }),
        texel: canvas.texel,
        stamps: (kind == "fur").then(|| crate::scene::nature::fur::Stamps::new(seed)),
        area,
    };
    let step = 0.6 * canvas.texel;
    let grain: Vec<Vec3> = canvas
        .items
        .iter()
        .map(|(_, d)| {
            if etch.area.flow != Vec3::ZERO {
                return etch.area.flow;
            }
            let (a, b) = d.mesh.bounds(None).unwrap_or_default();
            let (sc, turn, _) = d.matrix.to_scale_rotation_translation();
            turn * Vec3::AXES[((b - a) * sc.abs()).max_position()]
        })
        .collect();
    let mirror = etch.area.mirror.filter(|_| !line);
    let touched = std::sync::atomic::AtomicBool::new(false);
    // Hair is costly to look up. Once for every texel is enough, the slope
    // comes from the texels beside it.
    let coat: Option<Vec<(f32, f32, Vec3)>> =
        etch.seeds.as_ref().filter(|_| kind == "fur").map(|seeds| {
            let one = |t: &Spot| {
                if etch.area.share(t) * amount <= 0.003 {
                    return (0., 0., t.color);
                }
                let (mut p, mut n) = (t.p, t.n);
                if let Some(m) = mirror.filter(|m| t.p[m.0] < m.1) {
                    p = flip(p, m);
                    n[m.0] = -n[m.0];
                }
                etch.hairs(seeds, p, n, t.color)
            };
            canvas.spots.par_iter().map(one).collect()
        });
    let slopes = (coat.as_ref()).map(|c| canvas.slope(&c.iter().map(|c| c.0).collect::<Vec<_>>()));
    canvas.paint(|i, t: &mut Spot| {
        let k = etch.area.share(t) * amount;
        if k <= 0.003 {
            return;
        }
        let hair = coat.as_ref().map(|c| c[i]);
        let long = grain[t.item as usize];
        let look = |p: Vec3| {
            // One half decides for both, so the sides match exactly.
            match mirror {
                Some(m) if p[m.0] < m.1 => {
                    let mut n = t.n;
                    n[m.0] = -n[m.0];
                    etch.at(flip(p, m), n, long)
                }
                _ => etch.at(p, t.n, long),
            }
        };
        let u = t.n.any_orthonormal_vector();
        let v = t.n.cross(u);
        let (h, tone) = hair.map_or_else(|| look(t.p), |c| (c.0, c.1));
        if h != 0. || tone != 0. {
            touched.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        // Differences both ways keep round shapes round.
        let slope = |d: Vec3| (look(t.p + d * step).0 - look(t.p - d * step).0) / (2. * step);
        let grad = match &slopes {
            Some(s) => s[i].unwrap_or_default(),
            None if etch.depth == 0. => Vec3::ZERO,
            None => u * slope(u) + v * slope(v),
        };
        let grad = grad.clamp_length_max(2.5) * k;
        if grad != Vec3::ZERO {
            t.bump = (t.bump - grad).normalize_or(t.bump);
        }
        if vary > 0. {
            // No two scales have quite the same color, and whole patches of
            // skin run warmer or darker.
            let id = match mirror {
                Some(m) if t.p[m.0] < m.1 => {
                    let mut n = t.n;
                    n[m.0] = -n[m.0];
                    etch.mark(flip(t.p, m), n)
                }
                _ => etch.mark(t.p, t.n),
            };
            let patch = fbm(t.p / (9. * size), 3, seed ^ 77);
            let value = 1. + vary * k * (0.9 * (id - 0.5) + 0.45 * patch);
            let hue = vary * k * ((id * 17.).fract() - 0.5 + 0.8 * patch);
            t.color *=
                (vec3(1. + 0.5 * hue, 1. + 0.08 * hue, 1. - 0.5 * hue) * value).max(Vec3::ZERO);
        }
        if let Some((_, _, color)) = hair {
            t.color = t.color.lerp(color, k);
        }
        let tone = tone.clamp(-1., 1.) * k;
        t.color *= 1. + tone * shade * if tone < 0. { 0.75 } else { 0.25 };
        t.rough = (t.rough - 0.12 * tone * shade).clamp(0.04, 1.);
        let mark = match kind {
            "cracks" | "splits" | "groove" | "seam" | "panels" | "scratches" | "pores"
            | "crease" => (-tone).max(0.),
            // Patches cover to the middle, which is only deeper in color.
            "patches" => (1.45 * tone).clamp(0., k),
            "rosettes" | "stripes" => tone.max(0.),
            "scar" => (h.abs() / etch.depth.abs().max(1e-9)).min(1.) * k,
            _ => (h / etch.depth).clamp(0., 1.) * k,
        };
        if let Some(c) = tint {
            let c = if kind == "patches" {
                // Warm and light along the rim, deep in the middle, with the
                // short streaks of a hide.
                let q = t.p / size;
                let spots = 0.5 * fbm(q * 2.2, 2, seed ^ 81) + 0.4 * fbm(q * 26., 2, seed ^ 82);
                let deep = (smooth(0., 1., (1. - tone) / 0.3) + spots).clamp(-0.3, 1.3);
                c * vec3(1.42, 1.24, 1.05).lerp(vec3(0.74, 0.62, 0.55), deep)
            } else {
                c * (0.75 + 0.35 * tone)
            };
            t.color = t.color.lerp(c, mark);
        }
        if let Some(c) = glow {
            t.glow = t.glow.max(c * mark);
        }
    })?;
    Ok((size, touched.into_inner()))
}
