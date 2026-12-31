//! A cliff: buttresses and clefts along the wall, ledges up its face, a foot
//! of rubble and a broken skyline. The carving adds layers and joints.
use super::*;
use crate::scene::coat::noise::{cells, fbm, noise, unit};

/// Shares of the height that belong to the foot.
const FOOT: f32 = 0.2;

struct Crag {
    half: Vec3,
    tall: f32,
    /// Meters between two buttresses.
    wide: f32,
    /// Height, depth and phase of each ledge.
    ledges: Vec<(f32, f32, f32)>,
    sharp: f32,
    seed: u32,
}
impl Crag {
    /// The outline without any relief, a block with round corners.
    fn plan(&self, a: f32) -> Vec2 {
        let d = Vec2::from_angle(a);
        let r = (d.x.abs().powf(3.4) + d.y.abs().powf(3.4)).powf(-1. / 3.4);
        d * r * self.half.truncate()
    }
    fn column(&self, q: Vec2) -> (f32, f32) {
        let bend = 0.3 * fbm(q.extend(3.) / self.wide * 0.7, 2, self.seed ^ 5);
        let c = cells((q / self.wide + bend).extend(0.5), self.seed ^ 17);
        (c.edge, c.id)
    }
    /// How high the rock stands above a place.
    fn top(&self, q: Vec2) -> f32 {
        let (edge, id) = self.column(q);
        let low = 0.5 * smooth(0.4, 1., id) * smooth(0., 0.1, edge);
        let far = (q / self.half.truncate()).length();
        let worn = 0.1 * fbm(q.extend(9.) / self.wide * 1.6, 3, self.seed ^ 7);
        self.tall * (1. - low - 0.1 * smooth(0.5, 1.2, far) + worn - 0.03)
    }
    /// How far a buttress stands out, and the cleft beside it.
    fn stand(&self, edge: Vec2) -> f32 {
        let (joint, id) = self.column(edge);
        0.42 * (id * 7.3).fract() - 0.24 - 0.15 * (1. - smooth(0., 0.2, joint))
    }
    /// A point of the wall without its height, `t` from the ground to the rim.
    fn side(&self, edge: Vec2, stand: f32, t: f32) -> Vec2 {
        let room = self.half.truncate().min_element();
        let out = edge.normalize();
        let mut push = stand * room;
        push += 0.1
            * room
            * fbm(
                edge.extend(t * self.tall * 0.4) / self.wide,
                3,
                self.seed ^ 11,
            );
        for &(at, deep, phase) in &self.ledges {
            let here = noise((edge / self.wide * 0.5).extend(phase), self.seed ^ 23);
            let at = at + 0.05 * here;
            let deep = deep * (0.75 + 1.1 * here).clamp(0.12, 1.6);
            push -= deep * room * smooth(at - 0.012, at + 0.016 + 0.05 * (1. - self.sharp), t);
        }
        // Rubble leans against the wall.
        let k = (1. - t / FOOT).max(0.);
        let heap = 0.75 + 0.7 * fbm(edge.extend(1.) / self.wide * 1.3, 2, self.seed ^ 29);
        push += k.powf(1.3) * FOOT * self.tall * heap.clamp(0.25, 1.4);
        let q = edge * 0.8 + out * push;
        q - out * smooth(0.94, 1., t) * 0.05 * room
    }
}
/// Takes off what is narrower than `2 * k + 1` steps: such splinters fall.
fn open(v: Vec<f32>, k: usize) -> Vec<f32> {
    let n = v.len();
    let near = |v: &[f32], pick: fn(f32, f32) -> f32| -> Vec<f32> {
        (0..n)
            .map(|i| {
                (0..=2 * k)
                    .map(|j| v[(i + n + j - k) % n])
                    .reduce(pick)
                    .unwrap()
            })
            .collect()
    };
    near(&near(&v, f32::min), f32::max)
}
/// Fine enough for the shape. It is thinned afterwards.
pub(super) fn dense(half: Vec3, sharp: f32, seed: u32) -> Mesh {
    let mut dice = Dice::new(seed, 733);
    let tall = 2. * half.z;
    let count = 2 + (dice.next() * 2.4) as usize;
    let crag = Crag {
        half,
        tall,
        wide: (0.42 * tall).min(0.5 * half.truncate().max_element()),
        ledges: (0..count)
            .map(|i| {
                let at = 0.3 + 0.6 * (i as f32 + dice.span(0.1, 0.9)) / count as f32;
                (at, dice.span(0.06, 0.2), dice.span(0., 40.))
            })
            .collect(),
        sharp,
        seed: seed ^ (unit(seed.wrapping_mul(0x9E37_79B9)) * 9e4) as u32,
    };
    let (n, rows, rings) = (160usize, 60usize, 9usize);
    let plan: Vec<Vec2> = (0..n)
        .map(|i| crag.plan(i as f32 * TAU / n as f32))
        .collect();
    let round: f32 = (0..n).map(|i| plan[i].distance(plan[(i + 1) % n])).sum();
    let slim = ((0.2 * crag.wide * n as f32 / round) as usize).clamp(1, n / 8);
    let mut stand = open(plan.iter().map(|p| crag.stand(*p)).collect(), slim);
    // Clefts open like a wedge, layers carved into a slit would cross.
    for _ in 0..4 {
        stand = (0..n)
            .map(|i| 0.25 * (stand[(i + n - 1) % n] + stand[(i + 1) % n]) + 0.5 * stand[i])
            .collect();
    }
    let rim = (0..n).map(|i| crag.top(crag.side(plan[i], stand[i], 1.)));
    let rim = open(rim.collect(), 2 * slim);
    let mut positions: Vec<Vec3> = (0..=rows)
        .into_par_iter()
        .flat_map_iter(|j| {
            let (crag, plan, stand, rim) = (&crag, &plan, &stand, &rim);
            let t = j as f32 / rows as f32;
            (0..n).map(move |i| crag.side(plan[i], stand[i], t).extend(rim[i] * t))
        })
        .collect();
    // The top closes over its rim, the bottom is flat.
    for k in 1..rings {
        let far = 1. - k as f32 / rings as f32;
        let ring: Vec<Vec2> = (0..n)
            .map(|i| positions[rows * n + i].truncate() * far)
            .collect();
        // A rim with a hollow right behind it would be a row of teeth.
        let own = smooth(0.05, 0.75, 1. - far);
        let tops = (ring.iter().zip(&rim)).map(|(q, z)| z + (crag.top(*q) - z) * own);
        let slim = (slim as f32 / far) as usize;
        let tops = open(tops.collect(), slim.min(n / 4));
        positions.extend(ring.iter().zip(tops).map(|(q, z)| q.extend(z)));
    }
    let peak = positions.len() as u32;
    positions.push(Vec3::Z * crag.top(Vec2::ZERO));
    positions.push(Vec3::ZERO);
    let mut indices = vec![];
    let at = |j: usize, i: usize| (j * n + i % n) as u32;
    for j in 0..rows + rings - 1 {
        for i in 0..n {
            let [a, b, c, d] = [at(j, i), at(j, i + 1), at(j + 1, i + 1), at(j + 1, i)];
            indices.extend([a, b, c, a, c, d]);
        }
    }
    for i in 0..n {
        let j = rows + rings - 1;
        indices.extend([at(j, i), at(j, i + 1), peak]);
        indices.extend([at(0, i + 1), at(0, i), peak + 1]);
    }
    Mesh {
        normals: positions.iter().map(|_| [0., 0., 1.]).collect(),
        uvs: (positions.iter())
            .map(|p| {
                let p = *p / tall;
                [p.x * 0.4 + p.y * 0.11 + 0.5, p.z * 0.4 + p.y * 0.07]
            })
            .collect(),
        positions: positions.into_iter().map(Into::into).collect(),
        indices,
    }
}
