//! What already stands on a piece of ground, and ground made level under a
//! house.
use super::*;
use std::f32::consts::SQRT_2;

/// How far it is to the next thing in the way, looked up from above.
pub(super) struct Site {
    lo: Vec2,
    cell: f32,
    n: [usize; 2],
    /// Meters to the closest place that is taken.
    free: Vec<f32>,
    /// Height of the ground, NaN beside it.
    top: Vec<f32>,
}
/// Points on a face no further apart than `step`.
fn cover(t: [Vec3; 3], step: f32, mut f: impl FnMut(Vec3)) {
    let [a, b, c] = t;
    let long = (b - a).length().max((c - a).length()).max((c - b).length());
    let n = ((long / step).ceil() as usize).clamp(1, 4096);
    for i in 0..=n {
        for j in 0..=n - i {
            f(a + ((b - a) * i as f32 + (c - a) * j as f32) / n as f32);
        }
    }
}
/// Things below this height over the ground are no obstacle, carpets of
/// leaves for example. Crowns above the other one let people and trees pass.
const LOW: f32 = 0.12;
const HIGH: f32 = 2.2;

impl Site {
    /// `ground` carries things, `skip` names parts that do not count.
    pub fn new(s: &Scene, ground: &[Draw], skip: &dyn Fn(&str) -> bool) -> Res<Self> {
        let (lo, hi) = ground
            .iter()
            .filter_map(Draw::world_bounds)
            .fold((Vec3::MAX, Vec3::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)));
        let size = (hi - lo).truncate();
        let cell = (size.max_element() / 640.).clamp(0.02, 2.);
        let n = (size / cell).to_array().map(|v| v.ceil() as usize + 1);
        let lo = lo.truncate();
        let at = |p: Vec3| -> Option<usize> {
            let q = (p.truncate() - lo) / cell;
            (q.min_element() >= 0. && (q.x as usize) < n[0] && (q.y as usize) < n[1])
                .then(|| q.y as usize * n[0] + q.x as usize)
        };
        let mut top = vec![f32::NAN; n[0] * n[1]];
        for d in ground {
            for f in 0..d.mesh.indices.len() / 3 {
                cover(d.tri_world(f), 0.6 * cell, |p| {
                    if let Some(k) = at(p) {
                        top[k] = top[k].max(p.z);
                    }
                });
            }
        }
        crate::operation::checkpoint()?;
        let mut taken = vec![false; top.len()];
        for (id, d) in s.draws() {
            if skip(&id) {
                continue;
            }
            let water = id.ends_with(".water");
            let Some((a, b)) = d.world_bounds() else {
                continue;
            };
            let end = lo + size;
            if a.x > end.x || a.y > end.y || b.x < lo.x || b.y < lo.y {
                continue;
            }
            for f in 0..d.mesh.indices.len() / 3 {
                cover(d.tri_world(f), 0.6 * cell, |p| {
                    let Some(k) = at(p) else { return };
                    let over = p.z - top[k];
                    taken[k] |= if water {
                        over > 0.
                    } else {
                        over > LOW && over < HIGH
                    };
                });
            }
        }
        crate::operation::checkpoint()?;
        // The inside of a house is taken too: whatever cannot be reached from
        // the rim of the ground.
        let mut open = vec![false; taken.len()];
        let mut todo: Vec<usize> = (0..taken.len())
            .filter(|k| {
                let (x, y) = (k % n[0], k / n[0]);
                x == 0 || y == 0 || x == n[0] - 1 || y == n[1] - 1
            })
            .filter(|k| !taken[*k])
            .collect();
        todo.iter().for_each(|k| open[*k] = true);
        while let Some(k) = todo.pop() {
            let (x, y) = (k % n[0], k / n[0]);
            let next = [
                (x > 0).then(|| k - 1),
                (x + 1 < n[0]).then(|| k + 1),
                (y > 0).then(|| k - n[0]),
                (y + 1 < n[1]).then(|| k + n[0]),
            ];
            for q in next.into_iter().flatten() {
                if !taken[q] && !open[q] {
                    open[q] = true;
                    todo.push(q);
                }
            }
        }
        // Distances run over the grid twice, down and back up.
        let mut free: Vec<f32> = (0..taken.len())
            .map(|k| if open[k] { f32::MAX } else { 0. })
            .collect();
        let near = [(-1, 0, 1.), (0, -1, 1.), (-1, -1, SQRT_2), (1, -1, SQRT_2)];
        for back in [false, true] {
            for i in 0..free.len() {
                let k = if back { free.len() - 1 - i } else { i };
                let (x, y) = ((k % n[0]) as isize, (k / n[0]) as isize);
                for (dx, dy, step) in near {
                    let (dx, dy) = if back { (-dx, -dy) } else { (dx, dy) };
                    let (x, y) = (x + dx, y + dy);
                    if x >= 0 && y >= 0 && x < n[0] as isize && y < n[1] as isize {
                        let there = free[y as usize * n[0] + x as usize] + step * cell;
                        free[k] = free[k].min(there);
                    }
                }
            }
        }
        Ok(Self {
            lo,
            cell,
            n,
            free,
            top,
        })
    }
    fn index(&self, p: Vec2) -> Option<usize> {
        let q = (p - self.lo) / self.cell;
        (q.min_element() >= 0. && (q.x as usize) < self.n[0] && (q.y as usize) < self.n[1])
            .then(|| q.y as usize * self.n[0] + q.x as usize)
    }
    /// Room for something of this radius.
    pub fn allows(&self, p: Vec2, r: f32) -> bool {
        self.index(p).is_none_or(|k| self.free[k] > r)
    }
    /// A house fits with this much air around it.
    pub fn holds(&self, foot: &Foot, air: f32) -> bool {
        let n = 10;
        (0..=n * n + 2 * n).all(|k| {
            let q = vec2((k % (n + 1)) as f32, (k / (n + 1)) as f32) / n as f32 * 2. - 1.;
            let p = foot.center + foot.turn.rotate(q * foot.half);
            self.index(p)
                .is_some_and(|k| !self.top[k].is_nan() && self.free[k] > air)
        })
    }
    /// Highest and lowest ground below a box, `None` where it sticks out.
    pub fn under(&self, foot: &Foot) -> Option<[f32; 3]> {
        let (mut lo, mut hi, mut sum) = (f32::MAX, f32::MIN, 0.);
        let n = 8;
        for i in 0..=n {
            for j in 0..=n {
                let q = vec2(i as f32, j as f32) / n as f32 * 2. - 1.;
                let z = self.top[self.index(foot.center + foot.turn.rotate(q * foot.half))?];
                if z.is_nan() {
                    return None;
                }
                (lo, hi, sum) = (lo.min(z), hi.max(z), sum + z);
            }
        }
        Some([lo, hi, sum / ((n + 1) * (n + 1)) as f32])
    }
}

/// Where a house stands.
#[derive(Clone, Copy)]
pub(super) struct Foot {
    pub center: Vec2,
    pub half: Vec2,
    /// Direction of its own x axis.
    pub turn: Vec2,
}
impl Foot {
    /// Meters outside of the box.
    fn beside(&self, p: Vec2) -> f32 {
        let q = self.turn.conjugate().rotate(p - self.center).abs() - self.half;
        q.max(Vec2::ZERO).length()
    }
}
trait Conjugate {
    fn conjugate(self) -> Self;
}
impl Conjugate for Vec2 {
    fn conjugate(self) -> Self {
        vec2(self.x, -self.y)
    }
}
/// Is it a building? It is wide and lies flat on most of its base.
pub(super) fn level_base(draws: &[(String, Draw)], lo: Vec3, hi: Vec3) -> bool {
    let size = (hi - lo).truncate();
    if size.min_element() < 2. {
        return false;
    }
    let cell = size / 12.;
    let mut hit = [false; 144];
    for (_, d) in draws {
        for f in 0..d.mesh.indices.len() / 3 {
            let t = d.tri_world(f);
            if t.iter().all(|p| p.z < lo.z + 0.02 * size.max_element()) {
                cover(t, 0.6 * cell.min_element(), |p| {
                    let q = ((p.truncate() - lo.truncate()) / cell).min(Vec2::splat(11.));
                    hit[q.y as usize * 12 + q.x as usize] = true;
                });
            }
        }
    }
    hit.iter().filter(|h| **h).count() >= 40
}

/// Cuts and fills the ground so that every house stands level. The bank
/// around it gets wider where more earth is moved.
pub(super) fn level(s: &mut Scene, ground: &[String], pads: &[(Foot, f32)]) -> Res<usize> {
    let mut moved = 0;
    for id in ground {
        let Some(o) = s.objects.get(id) else { continue };
        let matrix = glam::Mat4::from_scale_rotation_translation(o.scale, o.rotation, o.position);
        let back = matrix.inverse();
        let old = o.mesh.clone();
        let grid = {
            // Corners lie further apart than some walls are long.
            let t = old.indices.as_chunks::<3>().0;
            let a: f32 = t
                .iter()
                .take(4096)
                .map(|t| {
                    let [a, b, _] = t.map(|i| Vec3::from(old.positions[i as usize]));
                    matrix.transform_vector3(b - a).length()
                })
                .sum();
            a / t.len().clamp(1, 4096) as f32
        };
        let world: Vec<Vec3> = old
            .positions
            .par_iter()
            .map(|p| matrix.transform_point3((*p).into()))
            .collect();
        let new: Vec<Vec3> = world
            .par_iter()
            .map(|p| {
                let (mut sum, mut all, mut most) = (0., 0., 0f32);
                for (foot, level) in pads {
                    let d = foot.beside(p.truncate()) - 1.05 * grid;
                    if d <= 0. {
                        return p.with_z(*level);
                    }
                    let bank = (2.4 * (p.z - level).abs()).clamp(1.5 * grid, 12.);
                    let k = 1. - smooth(0., bank, d);
                    // The closer house decides, or its floor would end in a step.
                    let near = k / d;
                    sum += near * level;
                    all += near;
                    most = most.max(k);
                }
                if all > 0. {
                    p.with_z(p.z + (sum / all - p.z) * most)
                } else {
                    *p
                }
            })
            .collect();
        if new
            .iter()
            .zip(&world)
            .all(|(a, b)| (a.z - b.z).abs() < 1e-5)
        {
            continue;
        }
        let mut mesh = (*old).clone();
        for (p, w) in mesh.positions.iter_mut().zip(&new) {
            *p = back.transform_point3(*w).into();
        }
        let faces = old.indices.as_chunks::<3>().0;
        let normal = |p: &[[f32; 3]], t: &[u32; 3]| {
            let [a, b, c] = t.map(|i| Vec3::from(p[i as usize]));
            (b - a).cross(c - a)
        };
        let faceted = faces.iter().take(500).all(|t| {
            let n = normal(&old.positions, t).normalize_or_zero();
            t.iter()
                .all(|i| Vec3::from(old.normals[*i as usize]).dot(n) > 0.9999)
        });
        if faceted {
            for t in faces {
                let n = normal(&mesh.positions, t).normalize_or(Vec3::Z);
                t.iter().for_each(|i| mesh.normals[*i as usize] = n.into());
            }
        } else {
            let mut sum = HashMap::<[u32; 3], Vec3>::new();
            for t in faces {
                let n = normal(&mesh.positions, t);
                for i in t {
                    *sum.entry(crate::surface::key(old.positions[*i as usize]))
                        .or_default() += n;
                }
            }
            for (i, (a, b)) in new.iter().zip(&world).enumerate() {
                let near = pads
                    .iter()
                    .any(|(f, _)| f.beside(b.truncate()) < 14. + 3. * grid);
                if near || a != b {
                    let n = sum[&crate::surface::key(old.positions[i])];
                    mesh.normals[i] = n.normalize_or(Vec3::Z).into();
                }
            }
        }
        moved += 1;
        let mesh = Arc::new(mesh);
        intake::follow(s, id, &mesh);
        Arc::make_mut(&mut s.objects).get_mut(id).unwrap().mesh = mesh;
    }
    Ok(moved)
}
