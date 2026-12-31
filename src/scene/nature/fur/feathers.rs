//! Each feather grows two neighbours across and two half a step over in
//! each adjacent row. Walk the skin, so the rows continue over a UV seam.
use super::*;

pub(in crate::scene::nature) fn vane(seed: u32, u: f32, v: f32) -> Option<Dot> {
    if !(0.014..0.988).contains(&v) {
        return None;
    }
    let x = u - 0.04 * (v * PI).sin();
    let a = x.abs();
    let s = if x < 0. { seed } else { seed ^ 571 };
    let shaft = 0.051 - 0.034 * v;
    let t = (v - 0.014) / 0.974;
    // A broad shoulder and a tapered, slightly split edge.
    let width = 0.946
        * (PI * t.powf(0.88))
            .sin()
            .max(0.)
            .powf(0.34 + 0.17 * (seed % 3) as f32 / 2.);
    let barb = v - (0.245 + 0.045 * v) * a + 0.056 * a * a;
    let row = barb * 33. + 0.11 * noise(vec3(a * 6., v * 10., 1.), s);
    let id = mix32(s ^ (row.floor() as i32 as u32));
    let grain = (id % 257) as f32 / 257.;
    let split = if id % 37 < 2 {
        0.14 * (1. - (row.rem_euclid(1.) * 2. - 1.).abs())
    } else {
        0.
    };
    let edge = width * (0.98 + 0.026 * grain - split);
    if a > edge {
        return None;
    }
    let out = a / width.max(0.001);
    let rib = 1. - smooth(0.3, 1.2, a / shaft);
    let shadow = 1. - smooth(0.2, 1., a / (shaft * 2.5));
    let rim = smooth(0.79, 0.91, out).max(smooth(0.918, 0.965, v));
    let r = (row * TAU).cos();
    let tone = (0.75 + 0.24 * grain + 0.14 * r)
        * (1.15 - 0.36 * out * out)
        * if x > 0. { 1.05 } else { 0.96 };
    let tone = tone + 1.04 * rib - 0.49 * shadow + 0.42 * rim;
    let height = 0.012 * (1. - out * out) + 0.003 * r + 0.01 * rib;
    Some((tone, height, 1., v))
}

pub(super) struct Plumage<'a> {
    pub draws: &'a [Draw],
    pub tree: &'a Tree,
    pub flow: Vec3,
    pub long: f32,
    pub wide: f32,
    pub lift: f32,
    pub vary: f32,
    pub floor: f32,
}
impl Plumage<'_> {
    fn project(&self, r: &Root, p: Vec3, limit: f32) -> Option<Root> {
        let t = self.tree.nearest(p, Some(r.n), limit)?;
        let d = &self.draws[t.object];
        let ids = d.mesh.indices.as_chunks::<3>().0[t.face];
        let n: Vec3 = (0..3)
            .map(|i| Vec3::from(d.mesh.normals[ids[i] as usize]) * t.weights[i])
            .sum();
        Some(Root {
            p: t.point,
            n: (d.normal_matrix() * n).normalize_or(t.flat),
            item: t.object,
            face: t.face,
            w: t.weights,
            size: r.size,
        })
    }

    pub fn rows(
        &self,
        candidates: &[Root],
        allows: impl Fn(Vec3, Vec3) -> bool,
        count: usize,
        scale: impl Fn(&Root) -> f32,
    ) -> Vec<Root> {
        let step = vec2(self.wide * 0.65, self.long * 0.44);
        let cell = step.max_element() * 1.6;
        let mut grid: Cells<Vec<usize>> = Cells::default();
        let mut roots: Vec<Root> = vec![];
        let mut next = 0;
        let mut starts = candidates.iter().copied();
        // Start on each part before filling rows. A small budget still
        // reaches both wings.
        let mut seen = vec![false; self.draws.len()];
        let mut islands = candidates
            .iter()
            .copied()
            .filter(|r| !std::mem::replace(&mut seen[r.item], true));
        while roots.len() < count {
            let mut add = |mut r: Root, roots: &mut Vec<Root>| {
                r.size = scale(&r);
                let run = crate::scene::coat::along(self.flow, r.n);
                let side = run.cross(r.n);
                let k = (r.p / cell).floor().as_ivec3();
                for i in 0..27 {
                    let at = k.saturating_add(glam::ivec3(i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1));
                    if let Some(ids) = grid.get(&at) {
                        for &j in ids {
                            let q = roots[j];
                            let d = q.p - r.p;
                            let offset = vec2(d.dot(side), d.dot(run)) / step;
                            if q.item == r.item
                                && q.n.dot(r.n) > 0.25
                                && offset.length() < 0.39 * (q.size + r.size)
                                && d.dot(r.n).abs() < 0.6 * cell
                            {
                                return;
                            }
                        }
                    }
                }
                grid.entry(k).or_default().push(roots.len());
                roots.push(r);
            };
            if let Some(start) = islands.next() {
                add(start, &mut roots);
                continue;
            }
            if next == roots.len() {
                let Some(start) = starts.next() else {
                    break;
                };
                add(start, &mut roots);
                continue;
            }
            let r = roots[next];
            next += 1;
            let run = crate::scene::coat::along(self.flow, r.n);
            let side = run.cross(r.n);
            for (u, v) in [
                (1., 0.),
                (-1., 0.),
                (0.5, 1.),
                (-0.5, 1.),
                (0.5, -1.),
                (-0.5, -1.),
            ] {
                let offset = (run * v * step.y + side * u * step.x) * r.size;
                if let Some(q) = self.project(&r, r.p + offset, offset.length() * 0.55)
                    && q.item == r.item
                    && allows(q.p, q.n)
                {
                    add(q, &mut roots);
                    if roots.len() >= count {
                        break;
                    }
                }
            }
        }
        roots
    }

    pub fn card(&self, r: &Root, uv: [Vec2; 2], dice: &mut Dice) -> Build {
        let mut b = Build::default();
        let run = crate::scene::coat::along(self.flow, r.n);
        let run = Quat::from_axis_angle(r.n, dice.span(-0.35, 0.35) * self.vary) * run;
        let side = run.cross(r.n);
        let length = self.long * r.size * dice.span(1. - 0.46 * self.vary, 1. + 0.48 * self.vary);
        let width = self.wide * r.size * dice.span(0.96, 1.08);
        let lift = self.lift * dice.span(0.88, 1.12);
        let slide = (1. - self.lift * self.lift).sqrt();
        for i in 0..3 {
            let t = i as f32 * 0.5;
            for j in 0..3 {
                let x = j as f32 - 1.;
                let delta = run * length * (t - 0.48) * slide + side * x * width * 0.5;
                let surface = self.project(r, r.p + delta, 0.72 * delta.length());
                let q = surface.filter(|q| q.item == r.item).unwrap_or(Root {
                    p: r.p + delta,
                    ..*r
                });
                let rise = -0.018 + 0.075 * t + lift * t * t + 0.044 * (1. - x * x);
                let p = q.p + q.n * length * rise;
                let n = q.n + side * x * 0.44 - run * (0.07 + 2. * t * lift);
                let st = vec2(uv[0].lerp(uv[1], 0.5 + 0.5 * x).x, uv[1].lerp(uv[0], t).y);
                let k = b.point(p.with_z(p.z.max(self.floor)), n, st);
                if i > 0 && j > 0 {
                    b.face(k - 4, k - 3, k);
                    b.face(k - 4, k, k - 1);
                }
            }
        }
        b
    }
}
