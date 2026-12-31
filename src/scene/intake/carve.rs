//! `carve`: relief that changes the shape itself. The parts grow together in
//! one fine skin, a formula moves every point of it, and the game mesh keeps
//! the large forms while its pictures take the rest.
use super::net::Net;
use super::remesh::{self, Surface};
use super::*;

/// Name, size and depth as shares of the whole, whether it only moves
/// sideways, and the height from 0 to 1. K is one over the size.
const RECIPES: &str = include_str!("carve.txt");

/// How much of the depth a place takes. The number stands for the formula.
#[derive(Clone)]
pub(in crate::scene) struct Weight(pub Arc<dyn Fn(Vec3, Vec3) -> f32 + Send + Sync>, pub u64);
impl std::fmt::Debug for Weight {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.1)
    }
}
/// Layers of rock worked into a block of land.
pub(in crate::scene) struct Land {
    pub size: f32,
    pub depth: f32,
    pub seed: u32,
    pub tris: usize,
    pub res: usize,
    pub weight: Weight,
}
pub(in crate::scene) fn land(s: &mut Scene, name: &str, l: Land) -> Res<()> {
    let text = (RECIPES.lines())
        .find_map(|l| l.strip_prefix("strata "))
        .and_then(|l| l.splitn(4, ' ').nth(3))
        .ok_or("strata is gone")?;
    let carve = Carve {
        text: text.to_owned(),
        size: Some(l.size),
        depth: Some(l.depth),
        usual: [1., 1.],
        level: true,
        seed: l.seed,
        fine: 360_000.,
        weight: Some(l.weight),
    };
    let own = [format!("tris={}", l.tris), format!("texture={}", l.res)];
    remesh::skin(s, name, &own[0], &[&own[1]], Some(carve))
}

#[derive(Clone, Debug)]
pub(super) struct Carve {
    text: String,
    size: Option<f32>,
    depth: Option<f32>,
    /// Shares of the extent when no size or depth is given.
    usual: [f32; 2],
    level: bool,
    seed: u32,
    /// Triangles of the fine skin: enough for what the pictures can show.
    fine: f32,
    weight: Option<Weight>,
}

pub(in crate::scene) fn run(s: &mut Scene, selector: &str, options: &[&str]) -> Res<()> {
    const OWN: [&str; 4] = ["depth", "size", "seed", "level"];
    const SKIN: [&str; 10] = [
        "tris",
        "triangles",
        "texture",
        "res",
        "name",
        "new",
        "blend",
        "solid",
        "detail",
        "focus",
    ];
    let names = || {
        let all = RECIPES.lines().filter(|l| !l.starts_with('#'));
        all.filter_map(|l| l.split_whitespace().next())
            .collect::<Vec<_>>()
    };
    let (mut own, mut skin, mut text, mut recipe) = (vec![], vec![], vec![], None);
    for o in options {
        match o.split_once('=') {
            Some((k, _)) if OWN.contains(&k) => own.push(*o),
            Some((k, _)) if SKIN.contains(&k) => skin.push(*o),
            Some(("symmetry" | "even", _)) => skin.push(*o),
            Some(_) => text.push(*o),
            None if text.is_empty() && recipe.is_none() => recipe = Some(*o),
            None => text.push(*o),
        }
    }
    let mut o = crate::parse::Options::parse(&own, &OWN)?;
    let mut carve = Carve {
        text: text.join(" "),
        size: o.number("size", 1e-4, 1e3)?,
        depth: o.number("depth", 0., 1e3)?,
        usual: [0.03, 0.012],
        level: o.toggle("level")?.unwrap_or(false),
        seed: o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32,
        fine: 360_000.,
        weight: None,
    };
    if let Some(name) = recipe {
        let line = (RECIPES.lines())
            .find(|l| l.split_whitespace().next() == Some(name))
            .ok_or_else(|| format!("carve S {} or height=FORMULA", names().join("|")))?;
        let mut words = line.split_whitespace().skip(1);
        let mut number = || words.next().and_then(|w| w.parse().ok()).unwrap_or(0.);
        carve.usual = [number(), number()];
        carve.level |= number() > 0.;
        carve.text = words.collect::<Vec<_>>().join(" ");
    } else if text.is_empty() {
        return Err(format!("carve S {} or height=FORMULA", names().join("|")));
    } else {
        // An own formula gives its height in meters.
        carve.usual[1] = 0.;
    }
    if !skin
        .iter()
        .any(|o| o.starts_with("tris") || o.starts_with("triangles"))
    {
        skin.push(if s.flat_style() {
            "tris=2500"
        } else {
            "tris=10000"
        });
    }
    if !skin
        .iter()
        .any(|o| o.starts_with("texture") || o.starts_with("res"))
    {
        skin.push(if s.flat_style() {
            "texture=off"
        } else {
            "texture=2048"
        });
    }
    let side = (skin.iter().rev())
        .find_map(|o| {
            o.strip_prefix("texture=")
                .or(o.strip_prefix("res="))?
                .parse::<f32>()
                .ok()
        })
        .unwrap_or(2048.);
    carve.fine = (0.11 * side * side).clamp(60_000., 360_000.);
    let first = skin.remove(0);
    remesh::skin(s, selector, first, &skin, Some(carve))
}

impl Carve {
    /// Moves the points of the surface, after cutting it fine enough, and
    /// tells how light the color is at each.
    pub fn work(&self, surface: &mut Surface, draws: &[Draw]) -> Res<Vec<f32>> {
        crate::operation::stage("carve");
        let (lo, hi) = (surface.0.iter())
            .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(*p), hi.max(*p))
            });
        let extent = (hi - lo).max_element();
        let size = self.size.unwrap_or(self.usual[0] * extent);
        let depth = (self.depth).unwrap_or(if self.size.is_some() {
            size * self.usual[1] / self.usual[0]
        } else {
            extent * self.usual[1]
        });
        let (p, f) = std::mem::take(surface);
        let area = |p: &[Vec3], f: &[[u32; 3]]| -> f32 {
            let one = |t: &[u32; 3]| {
                let [a, b, c] = t.map(|i| p[i as usize]);
                (b - a).cross(c - a).length() * 0.5
            };
            f.iter().map(one).sum()
        };
        // The relief needs several points across each ridge.
        let cell = (area(&p, &f) / (0.433 * self.fine)).sqrt().max(size / 9.);
        let mut net = Net::new(p, f);
        net.split_long(1.45 * cell);
        let (mut p, f, _) = net.finish();
        let normals = remesh::shaded(&p, &f).normals;
        let places: Vec<(Vec3, Vec3)> = (p.iter().copied())
            .zip(normals.into_iter().map(Vec3::from))
            .collect();
        let text = format!("K={:.5} D={depth:.5} {}", 1. / size, self.text);
        let grains = crate::scene::coat::grain::Grains::new(draws);
        // Clefts thinner than the skin would leave single deep points, so
        // every point takes the mean of the ground around it.
        let mut h = vec![0f32; places.len()];
        let around = [
            (0., 0.),
            (0.45, 0.15),
            (-0.15, 0.45),
            (-0.45, -0.15),
            (0.15, -0.45),
        ];
        for (a, b) in around {
            let near: Vec<(Vec3, Vec3)> = (places.iter())
                .map(|(p, n)| {
                    let u = n.any_orthonormal_vector();
                    (*p + (u * a + n.cross(u) * b) * 1.3 * cell, *n)
                })
                .collect();
            let some = crate::scene::coat::shader::heights(&text, self.seed, &near, &grains, cell)?;
            h.iter_mut().zip(some).for_each(|(h, v)| *h += 0.2 * v);
        }
        let named = self.usual[1] > 0.;
        let k = if named { depth } else { 1. };
        // Walls steeper than this fold over themselves once they are moved.
        let steep = if self.level { 2.2 } else { 1.3 } / k.max(1e-9);
        let mut edges: Vec<(u32, u32, f32)> = (f.iter())
            .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
            .filter(|(a, b)| a < b)
            .map(|(a, b)| (a, b, steep * p[a as usize].distance(p[b as usize])))
            .collect();
        edges.sort_unstable_by_key(|e| (e.0, e.1));
        for _ in 0..24 {
            let mut still = true;
            for &(a, b, most) in &edges {
                let (a, b) = (a as usize, b as usize);
                if h[a] < h[b] - most {
                    (h[a], still) = (h[b] - most, false);
                } else if h[b] < h[a] - most {
                    (h[b], still) = (h[a] - most, false);
                }
            }
            if still {
                break;
            }
        }
        let mut order = h.clone();
        order.sort_unstable_by(f32::total_cmp);
        let at = |k: f32| order[((order.len() - 1) as f32 * k) as usize];
        let (low, mean, high) = (at(0.03), at(0.5), at(0.95));
        for ((p, (_, n)), h) in p.iter_mut().zip(&places).zip(&h) {
            let way = if self.level {
                n.with_z(0.) * n.with_z(0.).length().min(1.)
            } else {
                *n
            };
            let share = self.weight.as_ref().map_or(1., |w| (w.0)(*p, *n));
            *p += way * (share * k * (h - mean)).clamp(-0.2 * extent, 0.2 * extent);
        }
        let span = (high - low).max(1e-9);
        let tones = h.iter().map(|h| {
            let t = ((h - low) / span).clamp(0., 1.);
            0.4 + 0.72 * t.sqrt()
        });
        let tones = tones.collect();
        *surface = (p, f);
        Ok(tones)
    }
}
