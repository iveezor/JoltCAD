//! Where a change applies and which way it runs along the surface.
use super::canvas::Spot;
use super::noise::{Cells, smooth};
use super::*;

pub(super) const AREA: [&str; 10] = [
    "at", "off", "radius", "path", "ring", "side", "height", "color", "mirror", "flow",
];

/// A piece of a cut line with its distance along and the length of the line.
#[derive(Clone)]
pub(super) struct Cut {
    ends: [Vec3; 2],
    along: f32,
    total: f32,
}
#[derive(Clone, Default)]
pub(super) struct Area {
    balls: Vec<Vec3>,
    radius: f32,
    /// Places left out, with their radius.
    off: Vec<(Vec3, f32)>,
    side: Option<Vec3>,
    height: Option<(f32, f32)>,
    color: Option<Vec3>,
    /// Axis and place of the mirror plane.
    pub mirror: Option<(usize, f32)>,
    /// Points close together on the surface, with their distance along.
    pub path: Vec<(Vec3, f32)>,
    /// A cut through the model: axis, place and the cut line.
    pub ring: Option<(usize, f32, Vec<Cut>)>,
    pub flow: Vec3,
}
fn points(v: &str, what: &str) -> Res<Vec<Vec3>> {
    v.split('/')
        .map(|p| crate::parse::split::<3>(p, what).map(Vec3::from))
        .collect()
}
impl Area {
    pub fn read(o: &mut crate::parse::Options, canvas: &Canvas) -> Res<Self> {
        let (lo, hi) = canvas.bounds();
        let mid = (lo + hi) * 0.5;
        let extent = (hi - lo).max_element();
        let axis = |v: &str| "xyz".find(v).filter(|_| v.len() == 1);
        let mut a = Self {
            flow: Vec3::ZERO,
            ..Self::default()
        };
        if let Some(v) = o.take("at") {
            a.balls = points(v, "at")?;
        }
        if let Some(v) = o.take("off") {
            let one = |p: &str| {
                let [x, y, z, r] = crate::parse::split::<4>(p, "off=x,y,z,radius")?;
                Ok((vec3(x, y, z), r.max(1e-6)))
            };
            a.off = v.split('/').map(one).collect::<Res<_>>()?;
        }
        let radius = o.number("radius", 1e-4, 1e4)?;
        a.radius = radius.unwrap_or(0.15 * extent);
        if let Some(v) = o.take("side") {
            a.side = Some(match v {
                "top" => Vec3::Z,
                "bottom" => Vec3::NEG_Z,
                "front" => Vec3::NEG_Y,
                "back" => Vec3::Y,
                "left" => Vec3::X,
                "right" => Vec3::NEG_X,
                _ => return Err("side=top|bottom|front|back|left|right".into()),
            });
        }
        if let Some(v) = o.take("height") {
            let [x, y] = crate::parse::split::<2>(v, "height")?;
            a.height = Some((x.min(y), x.max(y)));
        }
        if let Some(v) = o.take("color") {
            a.color = Some(crate::parse::hex_linear(v)?.into());
        }
        if let Some(v) = o.take("mirror") {
            let k = axis(v).ok_or("mirror=x|y|z")?;
            // Close to zero means zero, a model stands on its own middle.
            let at = if mid[k].abs() < 0.03 * extent {
                0.
            } else {
                mid[k]
            };
            a.mirror = Some((k, at));
        }
        if let Some(v) = o.take("ring") {
            let (k, at) = v
                .split_once(':')
                .ok_or("ring=x|y|z:PLACE, like ring=z:1.2")?;
            let k = axis(k).ok_or("ring=x|y|z:PLACE")?;
            let at: f32 = at.parse().map_err(|_| "ring=x|y|z:PLACE")?;
            if at < lo[k] || at > hi[k] {
                return Err(format!(
                    "ring at {at} misses the model, it reaches {:.3}..{:.3}",
                    lo[k], hi[k]
                ));
            }
            a.ring = Some((k, at, cut(canvas, k, at, extent)));
        }
        if let Some(v) = o.take("path") {
            let list = points(v, "path")?;
            if list.len() < 2 || list.len() > 256 {
                return Err("path needs 2..256 points x,y,z/x,y,z/..".into());
            }
            let tree = canvas.tree()?;
            let on = |p: Vec3| tree.nearest(p, None, f32::INFINITY).map_or(p, |n| n.point);
            let long: f32 = list.windows(2).map(|w| w[0].distance(w[1])).sum();
            let step = (long / 400.).max(2. * canvas.texel);
            let mut run = 0.;
            let mut last = on(list[0]);
            a.path.push((last, 0.));
            // A smooth curve through the points, laid onto the surface.
            for i in 0..list.len() - 1 {
                let p =
                    |k: isize| list[(i as isize + k).clamp(0, list.len() as isize - 1) as usize];
                let (p0, p1, p2, p3) = (p(-1), p(0), p(1), p(2));
                let n = (p1.distance(p2) / step).ceil().max(1.) as usize;
                for k in 1..=n {
                    let t = k as f32 / n as f32;
                    let q = 0.5
                        * (2. * p1
                            + (p2 - p0) * t
                            + (2. * p0 - 5. * p1 + 4. * p2 - p3) * t * t
                            + (3. * p1 - p0 - 3. * p2 + p3) * t * t * t);
                    let q = on(q);
                    run += q.distance(last);
                    last = q;
                    a.path.push((q, run));
                }
            }
        }
        if let Some(v) = o.take("flow") {
            a.flow = match v {
                "x" => Vec3::X,
                "y" => Vec3::Y,
                "z" => Vec3::Z,
                "down" => Vec3::NEG_Z,
                v => Vec3::from(crate::parse::split::<3>(v, "flow")?),
            }
            .try_normalize()
            .ok_or("flow must have a direction")?;
        }
        Ok(a)
    }
    /// Share of the change at a texel, 0..1.
    pub fn share(&self, s: &Spot) -> f32 {
        let mut k = 1f32;
        if !self.balls.is_empty() {
            let near = |c: &Vec3| {
                let mut d = s.p.distance(*c);
                if let Some(m) = self.mirror {
                    d = d.min(flip(s.p, m).distance(*c));
                }
                d
            };
            let d = self.balls.iter().map(near).fold(f32::INFINITY, f32::min);
            k *= 1. - smooth(0.65 * self.radius, self.radius, d);
        }
        for (c, r) in &self.off {
            let mut d = s.p.distance(*c);
            if let Some(m) = self.mirror {
                d = d.min(flip(s.p, m).distance(*c));
            }
            k *= smooth(0.65 * r, *r, d);
        }
        if let Some(d) = self.side {
            k *= smooth(0.15, 0.6, s.n.dot(d));
        }
        if let Some((lo, hi)) = self.height {
            let soft = (0.12 * (hi - lo)).max(1e-5);
            k *= smooth(lo - soft, lo + soft, s.p.z) * (1. - smooth(hi - soft, hi + soft, s.p.z));
        }
        if let Some(c) = self.color {
            // Compare hue and brightness as an eye does, not linear light.
            let e = |c: Vec3| c.max(Vec3::ZERO).map(f32::sqrt);
            k *= 1. - smooth(0.16, 0.3, e(s.color).distance(e(c)));
        }
        k
    }
    /// Distance to the line and the place along it.
    /// Distance beside the line, distance along it and its length.
    /// `reach` is as far beside the line as the caller looks.
    pub fn line(&self, p: Vec3, n: Vec3, reach: f32) -> Option<[f32; 3]> {
        if let Some((k, at, cuts)) = &self.ring {
            let slope = (1. - n[*k] * n[*k]).max(0.02).sqrt();
            let d = (p[*k] - at) / slope;
            if d.abs() > reach {
                return None;
            }
            let on = |c: &Cut| {
                let e = c.ends[1] - c.ends[0];
                let t = ((p - c.ends[0]).dot(e) / e.length_squared().max(1e-12)).clamp(0., 1.);
                let far = c.ends[0].lerp(c.ends[1], t).distance_squared(p);
                (far, c.along + t * e.length(), c.total)
            };
            let (_, along, total) = cuts.iter().map(on).min_by(|a, b| a.0.total_cmp(&b.0))?;
            return Some([d, along, total]);
        }
        if self.path.is_empty() {
            return None;
        }
        let near = |p: Vec3| {
            let (mut best, mut along, mut side) = (f32::INFINITY, 0., 1.);
            for w in self.path.windows(2) {
                let (a, b) = (w[0].0, w[1].0);
                let e = b - a;
                let t = ((p - a).dot(e) / e.length_squared().max(1e-12)).clamp(0., 1.);
                let c = a + e * t;
                let d = c.distance_squared(p);
                if d < best {
                    best = d;
                    along = w[0].1 + (w[1].1 - w[0].1) * t;
                    side = e.cross(p - c).dot(n);
                }
            }
            (best.sqrt().copysign(side), along)
        };
        let a = near(p);
        let (off, along) = match self.mirror {
            Some(m) => {
                let b = near(flip(p, m));
                if b.0.abs() < a.0.abs() { b } else { a }
            }
            None => a,
        };
        Some([off, along, self.path.last()?.1])
    }
}
/// Where a plane cuts the parts, as chains of short lines.
fn cut(canvas: &Canvas, k: usize, at: f32, extent: f32) -> Vec<Cut> {
    let key = |p: Vec3| (p / (2e-5 * extent)).round().as_ivec3();
    let mut out: Vec<Cut> = vec![];
    for (_, d) in canvas.parts() {
        let mut lines: Vec<[Vec3; 2]> = vec![];
        for i in 0..d.mesh.indices.len() / 3 {
            let t = d.tri_world(i);
            let mut ends = vec![];
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (x, y) = (a[k] - at, b[k] - at);
                if (x < 0.) != (y < 0.) {
                    ends.push(a.lerp(b, x / (x - y)));
                }
            }
            if let [a, b] = ends[..]
                && key(a) != key(b)
            {
                lines.push([a, b]);
            }
        }
        let mut meet: Cells<Vec<usize>> = Cells::default();
        for (i, l) in lines.iter().enumerate() {
            l.iter()
                .for_each(|p| meet.entry(key(*p)).or_default().push(i));
        }
        let mut used = vec![false; lines.len()];
        for first in 0..lines.len() {
            let start = out.len();
            let (mut i, mut from, mut run) = (first, lines[first][0], 0.);
            while !used[i] {
                used[i] = true;
                let [a, b] = lines[i];
                let ends = if key(a) == key(from) { [a, b] } else { [b, a] };
                out.push(Cut {
                    ends,
                    along: run,
                    total: 0.,
                });
                run += a.distance(b);
                from = ends[1];
                let next = meet[&key(from)].iter().find(|&&j| !used[j]);
                let Some(&j) = next else { break };
                i = j;
            }
            out[start..].iter_mut().for_each(|c| c.total = run);
        }
    }
    out
}
pub(super) fn flip(mut p: Vec3, (k, at): (usize, f32)) -> Vec3 {
    p[k] = 2. * at - p[k];
    p
}
/// The flow direction inside the surface.
pub(in crate::scene) fn along(flow: Vec3, n: Vec3) -> Vec3 {
    let flat = |v: Vec3| v - n * v.dot(n);
    // Fur and scales run to the tail and hang a little.
    let v = flat(if flow == Vec3::ZERO {
        vec3(0., 1., -0.45)
    } else {
        flow
    });
    if v.length_squared() > 0.02 {
        v.normalize()
    } else {
        flat(vec3(0.02, 0.05, -1.)).normalize_or(n.any_orthonormal_vector())
    }
}
