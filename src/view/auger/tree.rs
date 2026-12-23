//! A tree over every lamp and glowing triangle. Each node weighs up to eight
//! children by power, distance and facing, so a single random number finds a
//! light that matters to the point being shaded.
use super::*;

pub(super) enum Light {
    Lamp {
        p: Vec3,
        color: Vec3,
        range: f32,
        radius: f32,
    },
    Face {
        corners: [Vec3; 3],
        glow: Vec3,
        /// Triangle to read texture coordinates from, when the glow has one.
        tri: u32,
        textured: bool,
    },
}
impl Light {
    /// Bounding sphere, power and reach.
    fn summary(&self) -> Bound {
        match *self {
            Self::Lamp {
                p, color, range, ..
            } => Bound {
                lo: p,
                hi: p,
                // The falloff is flat near a lamp and close to inverse square
                // beyond a quarter of its range.
                soft: range * 0.265,
                power: crate::media::luma(color) * range * range * 0.07,
                reach: range,
            },
            Self::Face {
                corners: [a, b, c],
                glow,
                ..
            } => Bound {
                lo: a.min(b).min(c),
                hi: a.max(b).max(c),
                soft: 0.,
                power: crate::media::luma(glow) * (b - a).cross(c - a).length() * 0.5,
                reach: 1e15,
            },
        }
    }
}
#[derive(Clone, Copy)]
struct Bound {
    lo: Vec3,
    hi: Vec3,
    soft: f32,
    power: f32,
    reach: f32,
}
impl Bound {
    fn join(self, o: Self) -> Self {
        Self {
            lo: self.lo.min(o.lo),
            hi: self.hi.max(o.hi),
            soft: self.soft.max(o.soft),
            power: self.power + o.power,
            reach: self.reach.max(o.reach),
        }
    }
}
const LEAF: u32 = 0x8000_0000;
/// Rows of four numbers in one node and in one light.
const NODE: usize = 16;

struct Builder {
    bounds: Vec<Bound>,
    nodes: Vec<[[f32; 4]; NODE]>,
    /// Child slots from the root, three bits a level, lowest first.
    paths: Vec<u32>,
}
impl Builder {
    fn split(&self, ids: &mut [u32], parts: usize, out: &mut Vec<(usize, usize)>, at: usize) {
        if parts == 1 || ids.len() == 1 {
            out.push((at, at + ids.len()));
            return;
        }
        let middle = |i: u32| self.bounds[i as usize].lo + self.bounds[i as usize].hi;
        let (lo, hi) = ids.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &i| {
            (lo.min(middle(i)), hi.max(middle(i)))
        });
        let axis = (hi - lo).max_position();
        let half = ids.len() / 2;
        ids.select_nth_unstable_by(half, |&a, &b| {
            middle(a)[axis].total_cmp(&middle(b)[axis]).then(a.cmp(&b))
        });
        let (left, right) = ids.split_at_mut(half);
        self.split(left, parts / 2, out, at);
        self.split(right, parts / 2, out, at + half);
    }
    fn node(&mut self, ids: &mut [u32], path: u32, level: u32) -> (u32, Bound) {
        let slot = self.nodes.len();
        self.nodes.push([[0.; 4]; NODE]);
        let mut parts = Vec::with_capacity(8);
        self.split(ids, 8, &mut parts, 0);
        let mut whole: Option<Bound> = None;
        for (k, (from, to)) in parts.into_iter().enumerate() {
            let here = path | (k as u32) << (3 * level);
            let (link, b) = if to - from == 1 {
                let id = ids[from];
                self.paths[id as usize] = here;
                (id | LEAF, self.bounds[id as usize])
            } else {
                self.node(&mut ids[from..to], here, level + 1)
            };
            let center = (b.lo + b.hi) * 0.5;
            let radius = (b.hi - b.lo).length() * 0.5 + b.soft;
            self.nodes[slot][k] = center.extend(radius.max(1e-6)).to_array();
            self.nodes[slot][k + 8] = [b.power, b.reach, f32::from_bits(link), 0.];
            whole = Some(whole.map_or(b, |w| w.join(b)));
        }
        (slot as u32, whole.unwrap())
    }
}
/// Nodes, then lights in their given order. Also returns where lights begin.
pub(super) fn grow(lights: &[Light]) -> (Vec<[f32; 4]>, u32) {
    if lights.is_empty() {
        return (Vec::new(), 0);
    }
    let mut b = Builder {
        bounds: lights.iter().map(Light::summary).collect(),
        nodes: Vec::with_capacity(lights.len() / 4 + 1),
        paths: vec![0; lights.len()],
    };
    let mut ids: Vec<_> = (0..lights.len() as u32).collect();
    b.node(&mut ids, 0, 0);
    let mut out = b.nodes.as_flattened().to_vec();
    let first = out.len() as u32;
    for (light, &path) in lights.iter().zip(&b.paths) {
        let path = f32::from_bits(path);
        match *light {
            Light::Lamp {
                p,
                color,
                range,
                radius,
            } => out.extend([
                p.extend(path).to_array(),
                [range, radius, 0., f32::from_bits(LEAF)],
                [0.; 4],
                color.extend(0.).to_array(),
            ]),
            Light::Face {
                corners: [a, b, c],
                glow,
                tri,
                textured,
            } => out.extend([
                a.extend(path).to_array(),
                (b - a).extend(f32::from_bits(tri)).to_array(),
                (c - a)
                    .extend(f32::from_bits(u32::from(textured)))
                    .to_array(),
                glow.extend((b - a).cross(c - a).length() * 0.5).to_array(),
            ]),
        }
    }
    (out, first)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_light_is_reached_by_its_path() {
        for count in [1usize, 2, 7, 8, 9, 64, 65, 1000] {
            let lights: Vec<_> = (0..count)
                .map(|i| Light::Lamp {
                    p: vec3((i * 7 % 13) as f32, (i * 5 % 11) as f32, i as f32 * 0.1),
                    color: Vec3::splat(1. + (i % 3) as f32),
                    range: 5.,
                    radius: 0.1,
                })
                .collect();
            let (data, first) = grow(&lights);
            let mut total = 0.;
            for i in 0..count {
                let mut path = data[first as usize + i * 4][3].to_bits();
                let mut node = 0;
                loop {
                    let child = data[node * NODE + 8 + (path & 7) as usize];
                    let link = child[2].to_bits();
                    path >>= 3;
                    if link & LEAF != 0 {
                        assert_eq!(link & !LEAF, i as u32);
                        total += child[0];
                        break;
                    }
                    node = link as usize;
                }
            }
            let root: f32 = data[8..16].iter().map(|c| c[0]).sum();
            assert!((root / total - 1.).abs() < 1e-3, "{count}");
        }
    }
}
