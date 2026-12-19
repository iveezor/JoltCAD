//! Ray-cast a guide in the host's local frame. Check the relief, supported
//! footprint and back wall before the generated wire can replace its owner.
use super::*;
use crate::rays::{Contact, Tree};

pub(super) struct Patch {
    tree: Tree,
    items: [Draw; 1],
    axis: Vec3,
    allowed: Vec<bool>,
    keepouts: Vec<(Vec3, f32)>,
    margin: f32,
    pub embed: f32,
    wall: f32,
    reach: f32,
    eps: f32,
    probes: std::cell::Cell<usize>,
}

impl Patch {
    pub fn new(o: &Object, options: &Opts) -> Res<Self> {
        if !(1..=250_000).contains(&o.tris()) || surface::audit(&o.mesh)[..2] != [0, 0] {
            return Err("mounted trim needs a sealed host of at most 250000 triangles".into());
        }
        let d = Draw {
            mesh: o.mesh.clone(),
            matrix: Mat4::IDENTITY,
            mat: Material::default(),
        };
        let scale = d
            .mesh
            .positions
            .iter()
            .map(|p| Vec3::from(*p).abs().max_element())
            .fold(0_f32, f32::max);
        let eps = (scale * f32::EPSILON * 8.).max(2e-8);
        let items = [d];
        let tree = Tree::new(&items)?;
        let axis = options
            .vector("axis", -Vec3::Z)?
            .try_normalize()
            .ok_or("zero projection axis")?;
        let keepouts = options.spheres("keepout", 64, 1e-7, 1e6)?;
        let mut allowed = vec![true; o.tris()];
        if let Some(v) = options.get("faces") {
            allowed.fill(false);
            let mut total = 0;
            for token in v.split(',') {
                let (a, b) = token.split_once('-').unwrap_or((token, token));
                let lo = integer(a, 0, o.tris() - 1)?;
                let hi = integer(b, lo, o.tris() - 1)?;
                total += hi - lo + 1;
                if total > o.tris() || allowed[lo..=hi].iter().any(|b| *b) {
                    return Err("overlapping patch face ranges".into());
                }
                allowed[lo..=hi].fill(true);
            }
        }
        Ok(Self {
            tree,
            items,
            axis,
            allowed,
            keepouts,
            margin: options.number("clearance", 0., 0., 1e5)?,
            embed: options.number("embed", 0.0005, 1e-7, 1e5)?,
            wall: options.number("wall", 0.0001, 0., 1e5)?,
            reach: options.number("reach", 1e6, 1e-6, 1e6)?,
            eps,
            probes: 0.into(),
        })
    }
    fn cast(&self, p: Vec3) -> Res<(Vec3, Contact)> {
        let probes = self.probes.get() + 1;
        if probes > 120_000 {
            return Err("projection sample budget exceeded".into());
        }
        self.probes.set(probes);
        // A ray exactly through a split UV seam can be rounded just outside
        // both adjacent triangles by the f32 ray test. Retry on either side
        // within a few local ULPs and retain the original projection line.
        let hit = self
            .ray(p, self.axis, self.reach, false)
            .ok_or("guide or footprint misses the host patch")?;
        if !self.allowed[hit.face] || hit.normal.dot(self.axis) > -0.1 {
            return Err(format!(
                "outside selected patch or grazing face {}",
                hit.face
            ));
        }
        let point = p + self.axis * hit.distance;
        Ok((point, hit))
    }
    fn ray(&self, p: Vec3, dir: Vec3, limit: f32, leaving: bool) -> Option<Contact> {
        let u = dir.any_orthonormal_vector() * self.eps;
        let v = dir.cross(u);
        [Vec3::ZERO, u + v, u - v, v - u, -u - v]
            .into_iter()
            .find_map(|jitter| {
                self.tree
                    .cast(&self.items, p + jitter, dir, limit)
                    .filter(|h| (h.normal.dot(dir) > 0.) == leaving)
            })
    }
    fn back(&self, p: Vec3, n: Vec3, depth: f32) -> Res<()> {
        let hit = self
            .ray(p - n * self.eps, -n, 4e6, true)
            .ok_or("could not verify a closed back wall")?;
        if hit.distance <= depth + self.wall {
            return Err(format!(
                "embed leaves insufficient wall, available {:.8} m",
                hit.distance + self.eps
            ));
        }
        Ok(())
    }
    pub fn project(&self, p: Vec3, width: f32, height: f32, cap: f32) -> Res<(Vec3, Vec3, Vec3)> {
        if self.embed >= height - self.eps {
            return Err("embed would bury the relief".into());
        }
        let (contact, hit) = self.cast(p)?;
        let n = hit.normal;
        if self.keepouts.iter().any(|&(c, r)| {
            contact.distance_squared(c) <= (r + width.max(height) * 0.5 + self.margin).powi(2)
        }) {
            return Err("wire intersects a keep-out zone".into());
        }
        self.back(contact, n, self.embed * cap)?;
        Ok((
            contact + n * ((height * 0.5 - self.embed) * cap),
            contact,
            n,
        ))
    }
    #[allow(clippy::too_many_arguments)]
    pub fn verify(
        &self,
        p: Vec3,
        base: Vec3,
        n: Vec3,
        center: Vec3,
        x: Vec3,
        t: Vec3,
        w: f32,
        h: f32,
        points: &[Vec3],
        cap: f32,
    ) -> Res<f32> {
        let lateral = n.cross(t).normalize_or(x);
        let radius = w.max(h) * 0.5 * cap;
        for dir in [
            lateral,
            -lateral,
            t,
            -t,
            (lateral + t) * 0.70710677,
            (lateral - t) * 0.70710677,
            (-lateral + t) * 0.70710677,
            (-lateral - t) * 0.70710677,
        ] {
            let step = dir * (radius + self.margin);
            let step = step - self.axis * step.dot(self.axis);
            let (edge, end) = self.cast(p + step)?;
            if n.dot(end.normal) < 0.5
                || edge.distance(base) > (radius + self.margin) * 2.5 + self.eps * 3.
            {
                return Err("wire footprint crosses a sharp edge or unsupported gap".into());
            }
        }
        if cap == 0. {
            return Ok(f32::INFINITY);
        }
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for &v in points {
            // Strip the projection-axis offset so vertices embedded beneath the
            // host surface still cast from the authored guide's outside plane.
            let off = v - center;
            let shift = off - self.axis * off.dot(self.axis);
            let (q, contact) = self.cast(p + shift)?;
            let d = (v - q).dot(contact.normal);
            if d < 0. {
                self.back(q, contact.normal, -d)?;
            }
            lo = lo.min(d);
            hi = hi.max(d);
        }
        if lo > self.eps * 3. || hi <= self.eps {
            return Err(
                "trim would float or lose exposed relief; adjust roll, embed or guide".into(),
            );
        }
        Ok(hi)
    }
    pub fn exclusions(&self, a: Vec3, b: Vec3, radius: f32) -> Res<()> {
        if self
            .keepouts
            .iter()
            .any(|&(p, r)| seg_dist_sq_3d(p, a, b) <= (r + radius + self.margin).powi(2))
        {
            return Err("wire segment crosses a keep-out zone".into());
        }
        Ok(())
    }
    pub fn check_span(&self, p: Vec3, center: Vec3, w: f32, h: f32, cap: f32) -> Res<()> {
        let (target, _, n) = self.project(p, w, h, cap)?;
        let error = (center - target).dot(n);
        if error > self.embed * cap + self.eps || error < -(h - self.embed) * cap - self.eps {
            return Err(
                "trim between stations loses contact; decrease chord or increase steps".into(),
            );
        }
        Ok(())
    }
}
