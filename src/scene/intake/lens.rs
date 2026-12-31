//! Places that matter more. Space swells around them before a body is melted
//! and shrinks back afterwards, so a face gets a finer grid and more of the
//! triangles than a thigh, and nothing in between has a seam.
use super::*;
use glam::{DMat3, DVec3};
use rayon::prelude::*;

#[derive(Clone, Copy, Debug)]
pub(super) struct Zone {
    at: DVec3,
    reach: f64,
    times: f64,
}
#[derive(Default, Debug)]
pub(super) struct Lens(Vec<Zone>);

/// How much closer a zone is looked at unless told.
const TIMES: f32 = 3.;

impl Lens {
    /// `x,y,z,r` or the names of parts, several with `/`, and `:3` for how
    /// much finer.
    pub fn read(s: &Scene, text: &str, both: bool) -> Res<Self> {
        const FORM: &str = "focus=PART*[:3] or focus=x,y,z,radius[:3], several with /";
        let parts: Vec<&str> = text.split('/').collect();
        let times = |part: &str| match part.rsplit_once(':') {
            Some((_, k)) => crate::parse::bounded(k, 1., 6., "focus").map(Some),
            None => Ok(None),
        };
        // One at the end counts for all that have none of their own.
        let usual = times(parts[parts.len() - 1])?.unwrap_or(TIMES);
        let mut out = vec![];
        let mut add = |at: Vec3, reach: f32, both: bool, times: f32| {
            let mut zone = Zone {
                at: at.as_dvec3(),
                reach: f64::from(reach),
                times: f64::from(times),
            };
            out.push(zone);
            if both {
                zone.at.x = -zone.at.x;
                out.push(zone);
            }
        };
        for part in parts {
            let times = times(part)?.unwrap_or(usual);
            let part = part.split(':').next().unwrap_or_default();
            let numbers: Vec<&str> = part.split(',').collect();
            if let [x, y, z, r] = numbers[..]
                && r.parse::<f32>().is_ok()
            {
                let r = crate::parse::bounded(r, 1e-4, 1e4, "focus radius")?;
                let at = vec3(&[x, y, z])?;
                add(at, r, both && at.x.abs() > 0.25 * r, times);
                continue;
            }
            let boxes: Vec<(Vec3, Vec3)> = (s.selected(part).map_err(|_| FORM)?.iter())
                .filter_map(|(_, d)| d.world_bounds())
                .collect();
            // Two hands are two places.
            let (left, right): (Vec<_>, Vec<_>) =
                (boxes.iter()).partition(|b: &&(Vec3, Vec3)| b.0.x + b.1.x > 0.);
            let apart = !left.is_empty()
                && !right.is_empty()
                && !boxes.iter().any(|b| b.0.x < 0. && b.1.x > 0.);
            let groups = if apart {
                vec![left, right]
            } else {
                vec![boxes.iter().collect()]
            };
            for g in groups {
                let lo = g.iter().map(|b| b.0).reduce(Vec3::min).ok_or(FORM)?;
                let hi = g.iter().map(|b| b.1).reduce(Vec3::max).ok_or(FORM)?;
                let at = (lo + hi) * 0.5;
                add(
                    at,
                    (hi - lo).max_element() * 0.5,
                    both && lo.x > 0. && !apart,
                    times,
                );
            }
        }
        if out.len() > 16 {
            return Err("focus takes up to 16 places".into());
        }
        Ok(Self(out))
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    fn swell(&self, p: DVec3) -> DVec3 {
        let push = |z: &Zone| {
            let d = p - z.at;
            let l = d.length();
            let k = if l < 1e-12 {
                1. / z.reach
            } else {
                (l / z.reach).tanh() / l
            };
            d * ((z.times - 1.) * z.reach * k)
        };
        p + self.0.iter().map(push).sum::<DVec3>()
    }
    pub fn at(&self, p: Vec3) -> Vec3 {
        self.swell(p.as_dvec3()).as_vec3()
    }
    /// The place that swells to `q`. Every zone only pushes away from its
    /// middle, so there is exactly one.
    pub fn back(&self, q: Vec3) -> Vec3 {
        let q = q.as_dvec3();
        let mut p = q;
        let mut miss = self.swell(p) - q;
        for _ in 0..60 {
            let far = miss.length();
            if far < 1e-9 {
                break;
            }
            let mut slope = DMat3::IDENTITY;
            for z in &self.0 {
                let d = p - z.at;
                let l = d.length().max(1e-9);
                let (u, t) = (d / l, l / z.reach);
                let grow = (z.times - 1.) * z.reach;
                let (along, across) = (grow / z.reach / t.cosh().powi(2), grow * t.tanh() / l);
                let uu = DMat3::from_cols(u * u.x, u * u.y, u * u.z);
                slope += uu * along + (DMat3::IDENTITY - uu) * across;
            }
            let step = slope.inverse() * miss;
            let mut k = 1.;
            loop {
                let next = p - step * k;
                let left = self.swell(next) - q;
                if left.length() < far || k < 1e-3 {
                    (p, miss) = (next, left);
                    break;
                }
                k *= 0.5;
            }
        }
        p.as_vec3()
    }
    /// The parts as they look through the lens. Long edges are cut first, as
    /// straight lines would miss the bend.
    pub fn draws(&self, draws: &[Draw]) -> Vec<Draw> {
        let long = |a: Vec3, b: Vec3| {
            let l = f64::from(a.distance(b));
            let mid = ((a + b) * 0.5).as_dvec3();
            self.0.iter().any(|z| {
                let near = (mid.distance(z.at) - 0.5 * l).max(0.);
                l > 0.2 * z.reach + 0.35 * near
            })
        };
        let one = |d: &Draw| {
            let world = |p: &[f32; 3]| d.matrix.transform_point3((*p).into());
            let mut p: Vec<Vec3> = d.mesh.positions.iter().map(world).collect();
            let mut f = d.mesh.indices.as_chunks::<3>().0.to_vec();
            if d.matrix.determinant() < 0. {
                f.iter_mut().for_each(|t| t.swap(1, 2));
            }
            for _ in 0..6 {
                let mut cut: HashMap<(u32, u32), u32> = HashMap::new();
                let mut next = Vec::with_capacity(f.len() * 2);
                for t in &f {
                    let mids = [0, 1, 2].map(|k| {
                        let (a, b) = (t[k], t[(k + 1) % 3]);
                        let (u, v) = (p[a as usize], p[b as usize]);
                        long(u, v).then(|| {
                            *cut.entry((a.min(b), a.max(b))).or_insert_with(|| {
                                p.push((u + v) * 0.5);
                                p.len() as u32 - 1
                            })
                        })
                    });
                    split(*t, mids, &mut next);
                }
                f = next;
                if cut.is_empty() || f.len() > 600_000 {
                    break;
                }
            }
            let positions: Vec<[f32; 3]> = p.par_iter().map(|p| self.at(*p).to_array()).collect();
            let n = positions.len();
            Draw {
                mesh: Arc::new(Mesh {
                    normals: vec![[0., 0., 1.]; n],
                    uvs: vec![[0.; 2]; n],
                    indices: f.into_flattened(),
                    positions,
                }),
                matrix: Mat4::IDENTITY,
                mat: d.mat.clone(),
            }
        };
        draws.iter().map(one).collect()
    }
}
/// A triangle with some of its sides cut in the middle.
fn split([a, b, c]: [u32; 3], mids: [Option<u32>; 3], out: &mut Vec<[u32; 3]>) {
    match mids {
        [None, None, None] => out.push([a, b, c]),
        [Some(x), Some(y), Some(z)] => {
            out.extend([[a, x, z], [x, b, y], [z, y, c], [x, y, z]]);
        }
        [Some(x), None, None] => out.extend([[a, x, c], [x, b, c]]),
        [Some(x), Some(y), None] => out.extend([[x, b, y], [a, x, y], [a, y, c]]),
        // The other cases are these, turned.
        [m, n, Some(z)] => split([c, a, b], [Some(z), m, n], out),
        [None, Some(y), None] => split([b, c, a], [Some(y), None, None], out),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_lens_is_undone() {
        let zone = |x: f64, times| Zone {
            at: DVec3::new(x, 0.1, 1.6),
            reach: 0.12,
            times,
        };
        let lens = Lens(vec![zone(0.4, 4.), zone(-0.4, 4.), zone(0., 3.)]);
        for i in 0..400 {
            let t = i as f32 * 0.1;
            let p = Vec3::new(t.sin() * 0.6, (t * 1.7).cos() * 0.4, 0.05 * t);
            let back = lens.back(lens.at(p));
            assert!(back.distance(p) < 2e-6, "{p} came back as {back}");
        }
        let near = lens.at(Vec3::new(0., 0.1, 1.61)) - lens.at(Vec3::new(0., 0.1, 1.6));
        assert!(near.length() > 0.025, "{near}");
    }
}
