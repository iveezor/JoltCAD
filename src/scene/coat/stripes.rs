//! Stripes that run across the trunk and every limb and flow into each other
//! at the shoulder, as on a zebra or a tiger. A slowly rising number is laid
//! over the surface so that it climbs along each limb. Lines of the same
//! number are the stripes.
use super::canvas::Canvas;
use super::grain;
use super::noise::Cells;
use super::*;

/// Which way the limb under a place runs.
pub(super) struct Way {
    skin: Option<grain::Grains>,
    /// Into the frame of the skin, or the long axis of a plain part.
    into: glam::Mat4,
    turn: Quat,
    axis: Vec3,
}
impl Way {
    pub fn all(s: &Scene, canvas: &Canvas) -> Vec<Self> {
        (canvas.parts().iter())
            .map(|(id, d)| {
                let (a, b) = d.mesh.bounds(None).unwrap_or_default();
                let (sc, turn, _) = d.matrix.to_scale_rotation_translation();
                Self {
                    skin: s.grains(id).cloned(),
                    into: d.matrix.inverse(),
                    turn,
                    axis: turn * Vec3::AXES[((b - a) * sc.abs()).max_position()],
                }
            })
            .collect()
    }
    fn at(&self, p: Vec3, band: f32) -> Vec3 {
        // From the head back and down, so that limbs agree where they meet.
        let to = vec3(0.05, 0.7, -0.71);
        match &self.skin {
            Some(g) => {
                let to = self.turn.inverse() * to;
                self.turn * g.way(self.into.transform_point3(p), band, to)
            }
            None if self.axis.dot(to) < 0. => -self.axis,
            None => self.axis,
        }
    }
}

struct Node {
    p: Vec3,
    n: Vec3,
    /// The way the number climbs, 1 per meter.
    up: Vec3,
    value: f32,
    slope: Vec3,
}
pub(super) struct Climb {
    cell: f32,
    grid: Cells<u32>,
    nodes: Vec<Node>,
}
fn near(k: glam::IVec3, r: i32) -> impl Iterator<Item = glam::IVec3> {
    (-r..=r).flat_map(move |x| {
        (-r..=r).flat_map(move |y| (-r..=r).map(move |z| k + glam::ivec3(x, y, z)))
    })
}
impl Climb {
    pub fn new(canvas: &Canvas, ways: &[Way], size: f32) -> Self {
        let (lo, hi) = canvas.bounds();
        let extent = (hi - lo).max_element();
        let cell = (0.3 * size).max(extent / 160.);
        let key = |p: Vec3| (p / cell).floor().as_ivec3();
        let mut first: Cells<(Vec3, Vec3, u16)> = Cells::default();
        for t in &canvas.spots {
            first.entry(key(t.p)).or_insert((t.p, t.n, t.item));
        }
        let mut first: Vec<_> = first.into_iter().collect();
        first.sort_unstable_by_key(|f| f.0.to_array());
        let flat = |v: Vec3, n: Vec3| v - n * v.dot(n);
        let mut nodes: Vec<Node> = (first.par_iter())
            .map(|(_, (p, n, item))| {
                let up = flat(ways[*item as usize].at(*p, 0.05 * extent), *n);
                // A chest seen from the front has no such way: there it is down.
                let up = up + flat(-Vec3::Z, *n) * smooth(0.75, 0.2, up.length());
                Node {
                    p: *p,
                    n: *n,
                    up: up.normalize_or_zero(),
                    value: 0.,
                    slope: Vec3::ZERO,
                }
            })
            .collect();
        let grid: Cells<u32> = (first.iter().enumerate())
            .map(|(i, f)| (f.0, i as u32))
            .collect();
        let links: Vec<Vec<u32>> = (nodes.par_iter().zip(&first))
            .enumerate()
            .map(|(i, (a, f))| {
                near(f.0, 2)
                    .filter_map(|k| grid.get(&k).copied())
                    .filter(|&j| j as usize != i)
                    .filter(|&j| {
                        let b = &nodes[j as usize];
                        b.p.distance(a.p) < 1.9 * cell && b.n.dot(a.n) > 0.
                    })
                    .collect()
            })
            .collect();
        for _ in 0..6 {
            let next: Vec<Vec3> = (nodes.par_iter().zip(&links))
                .map(|(a, l)| {
                    let sum: Vec3 = l.iter().map(|&j| nodes[j as usize].up).sum();
                    flat(a.up * 2. + sum, a.n).normalize_or(a.up)
                })
                .collect();
            nodes.iter_mut().zip(next).for_each(|(a, up)| a.up = up);
        }
        // The rise between two neighbors, as well as all can have theirs.
        let rise = |i: usize, j: u32| {
            let (a, b) = (&nodes[i], &nodes[j as usize]);
            0.5 * (a.up + b.up).dot(a.p - b.p)
        };
        // A first guess by walking from neighbor to neighbor.
        let mut x = vec![f32::NAN; nodes.len()];
        for start in 0..nodes.len() {
            if !x[start].is_nan() {
                continue;
            }
            x[start] = nodes[start].p.dot(vec3(0.05, 0.7, -0.71));
            let mut line = std::collections::VecDeque::from([start]);
            while let Some(i) = line.pop_front() {
                for &j in &links[i] {
                    if x[j as usize].is_nan() {
                        x[j as usize] = x[i] - rise(i, j);
                        line.push_back(j as usize);
                    }
                }
            }
        }
        // Conjugate gradients on the sum of all mismatches.
        let spread = |x: &[f32]| -> Vec<f32> {
            (links.par_iter().enumerate())
                .map(|(i, l)| l.iter().map(|&j| x[i] - x[j as usize]).sum())
                .collect()
        };
        let dot = |a: &[f32], b: &[f32]| -> f32 {
            a.iter()
                .zip(b)
                .map(|(a, b)| f64::from(*a) * f64::from(*b))
                .sum::<f64>() as f32
        };
        let want: Vec<f32> = (links.par_iter().enumerate())
            .map(|(i, l)| l.iter().map(|&j| rise(i, j)).sum())
            .collect();
        let mut r: Vec<f32> = want.iter().zip(spread(&x)).map(|(w, s)| w - s).collect();
        let mut d = r.clone();
        let mut rr = dot(&r, &r);
        let enough = 1e-8 * dot(&want, &want).max(1e-20);
        for _ in 0..400 {
            if rr <= enough {
                break;
            }
            let q = spread(&d);
            let a = rr / dot(&d, &q).max(1e-30);
            x.iter_mut().zip(&d).for_each(|(x, d)| *x += a * d);
            r.iter_mut().zip(&q).for_each(|(r, q)| *r -= a * q);
            let next = dot(&r, &r);
            let b = next / rr;
            rr = next;
            d.iter_mut().zip(&r).for_each(|(d, r)| *d = r + b * *d);
        }
        // How it climbs at each node, for places between them.
        let slopes: Vec<Vec3> = (nodes.par_iter().zip(&links))
            .enumerate()
            .map(|(i, (a, l))| {
                let mut m = glam::Mat3::from_cols(a.n * a.n.x, a.n * a.n.y, a.n * a.n.z);
                m += glam::Mat3::IDENTITY * 1e-3;
                let mut b = a.up * 1e-3;
                for &j in l {
                    let v = (nodes[j as usize].p - a.p) / cell;
                    m += glam::Mat3::from_cols(v * v.x, v * v.y, v * v.z);
                    b += v * ((x[j as usize] - x[i]) / cell);
                }
                m.inverse() * b
            })
            .collect();
        for (i, a) in nodes.iter_mut().enumerate() {
            (a.value, a.slope) = (x[i], slopes[i]);
        }
        Self { cell, grid, nodes }
    }
    /// The number at a place, in meters walked along the limbs.
    pub fn at(&self, p: Vec3, n: Vec3) -> f32 {
        let (mut sum, mut all) = (0., 0.);
        for k in near((p / self.cell).floor().as_ivec3(), 1) {
            let Some(&i) = self.grid.get(&k) else {
                continue;
            };
            let a = &self.nodes[i as usize];
            let d = (p - a.p) / self.cell;
            let w = (1. - d.length_squared() / 2.6).max(0.).powi(2) * (a.n.dot(n) + 0.3).max(1e-3);
            sum += w * (a.value + a.slope.dot(p - a.p));
            all += w;
        }
        if all > 0. { sum / all } else { p.z }
    }
}
fn smooth(lo: f32, hi: f32, x: f32) -> f32 {
    super::noise::smooth(lo, hi, x)
}
