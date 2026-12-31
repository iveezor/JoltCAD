//! The same shoreline shapes the bed, wet bank and shallow water.
use super::*;
use crate::scene::coat::noise::{fbm, noise};

pub(super) struct Pond {
    pub center: Vec2,
    pub radius: f32,
    depth: f32,
    phase: f32,
    pub level: f32,
}

impl Pond {
    pub fn read(v: &str, wide: f32, seed: u32) -> Res<Self> {
        let (x, y, r, depth) = if v.split(',').count() == 3 {
            let [x, y, r] = crate::parse::split::<3>(v, "pond")?;
            (x, y, r, 0.21 * r)
        } else {
            let [x, y, r, d] = crate::parse::split::<4>(v, "pond")?;
            (x, y, r, d)
        };
        if !(wide / 48.0..=wide * 0.5).contains(&r) || !(0.001..=r).contains(&depth) {
            return Err("pond=x,y,radius[,depth] needs radius 1/48..1/2 of the long side and depth 0.001..radius".into());
        }
        Ok(Self {
            center: vec2(x, y),
            radius: r,
            depth,
            phase: Dice::new(seed, 251).next() * TAU,
            level: 0.,
        })
    }
    fn reach(&self, a: f32) -> f32 {
        self.radius
            * (0.9
                + 0.13 * (2. * a + self.phase).cos()
                + 0.08 * (3. * a - self.phase).sin()
                + 0.042 * (5. * a + self.phase).sin()
                + 0.024 * (8. * a).cos())
    }
    pub fn distance(&self, p: Vec2) -> f32 {
        let q = p - self.center;
        q.length() / self.reach(q.y.atan2(q.x))
    }
    pub fn carve(&self, p: Vec2, z: f32) -> f32 {
        let d = self.distance(p);
        let bed = self.level + self.depth * (1.25 * smooth(0.18, 1.34, d) - 1.);
        let bank = self.level + self.depth * (0.25 + 0.15 * smooth(1.3, 1.62, d));
        let target = bed + (bank - bed) * smooth(1.19, 1.4, d);
        target + (z - target) * smooth(1.28, 2.05, d)
    }
    pub fn wet(&self, p: Vec2, grain: f32) -> f32 {
        1. - smooth(1., 1.29, self.distance(p) + 0.11 * grain)
    }
    /// The ring above the wet edge that ground water keeps green, 0..1.
    pub fn bank(&self, p: Vec2, grain: f32) -> f32 {
        let d = self.distance(p);
        smooth(1.02, 1.16, d) * (1. - smooth(1.62, 1.82, d + 0.55 * grain))
    }
    pub fn water(&self, rim: &[Vec3], res: usize, seed: u32) -> Res<(Arc<Mesh>, Material)> {
        // An inset center can still be outside a round or scalloped outline.
        let inside = rim
            .iter()
            .zip(rim.iter().cycle().skip(1))
            .fold(false, |odd, (a, b)| {
                let (p, q) = (a.truncate() - self.center, b.truncate() - self.center);
                odd ^ ((p.y > 0.) != (q.y > 0.) && p.x + (q.x - p.x) * p.y / (p.y - q.y) > 0.)
            });
        if !inside {
            return Err("pond crosses the edge, move it inward or shrink its radius".into());
        }
        let near = rim.iter().map(|p| self.distance(p.truncate()));
        let near = near.fold(f32::INFINITY, f32::min);
        if near < 1.18 {
            let fits = self.radius * near / 1.2;
            return Err(format!(
                "pond crosses the edge, move it inward or use radius {fits:.3}"
            ));
        }
        let mut b = Build::default();
        let size = self.radius * 2.8;
        let point = |b: &mut Build, q: Vec2| {
            b.point(
                (self.center + q).extend(self.level),
                Vec3::Z,
                0.5 + q * vec2(1., -1.) / size,
            )
        };
        let c = point(&mut b, Vec2::ZERO);
        let n = 96;
        for i in 0..n {
            let a = i as f32 * TAU / n as f32;
            let q = vec2(a.cos(), a.sin()) * self.reach(a) * 1.12;
            point(&mut b, q);
            b.face(c, i + 1, (i + 1) % n + 1);
        }
        // A lake on a map is wider than any pond in a garden.
        let lake = if self.radius > 4. { 2 } else { 1 };
        let side = (res * lake).clamp(256, 1024 * lake);
        let mat = picture(side, size, |x, y| {
            let q =
                (vec2(x as f32 + 0.5, y as f32 + 0.5) / side as f32 - 0.5) * size * vec2(1., -1.);
            let d = self.distance(q + self.center);
            let p = (q / self.radius).extend(0.);
            let drift = fbm(p * 3., 3, seed);
            let wave = noise(p * vec3(11., 47., 1.) + drift * 2., seed ^ 31);
            let shine = smooth(0.5, 0.68, wave);
            let shallows = smooth(0.36, 1.04, d + 0.09 * drift + 0.02 * wave);
            let deep = vec3(0.012, 0.205, 0.278);
            let c = deep.lerp(vec3(0.052, 0.57, 0.51), shallows).lerp(
                vec3(0.53, 0.83, 0.59),
                0.74 * smooth(0.87, 1.04, d + 0.03 * wave),
            );
            (
                c * (1. + 0.15 * drift + 0.08 * wave) + 0.25 * shine,
                size * 0.00042 * wave,
                0.21,
            )
        });
        Ok((b.finish()?, mat))
    }
}
