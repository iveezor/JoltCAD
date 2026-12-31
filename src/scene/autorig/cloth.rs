//! Coats and skirts hang from the hips and go along with the legs below them.
//! Their hem says nothing about the body, so it is lifted before the fit.
use super::fit::Bone;
use super::*;
use crate::rays::Tree;

pub(super) struct Hem {
    /// Parts that hang around both legs, and their faces for looking up.
    ids: Vec<String>,
    tree: Tree,
    /// Where the legs part, the ground and the middle between the legs.
    fork: f32,
    ground: f32,
    mid: f32,
    tall: f32,
    /// Half the way between the hip joints, the hips, thigh and shin.
    half: f32,
    hips: u16,
    legs: [[u16; 2]; 2],
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
impl Hem {
    /// None when nothing hangs around the legs or no legs show below it.
    /// `bare` is the body without its clothes, when that is known.
    pub fn find(items: &[(String, Draw)], bare: Option<&[Draw]>) -> Option<Self> {
        let (lo, hi) = reach(items.iter().map(|i| &i.1));
        let (mid, tall) = ((lo.x + hi.x) * 0.5, (hi.z - lo.z).max(1e-9));
        let near = 0.004 * tall;
        // The lowest face above a height that crosses the middle.
        let crossing = |d: &Draw, above: f32| {
            (0..d.mesh.indices.len() / 3)
                .map(|i| d.tri_world(i))
                .filter(|t| {
                    let (l, h) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
                    l.x <= mid + near && h.x >= mid - near && h.z > above
                })
                .map(|t| t[0].z.min(t[1].z).min(t[2].z))
                .fold(f32::INFINITY, f32::min)
        };
        let hangs = |d: &Draw| {
            d.world_bounds().is_some_and(|(a, b)| {
                (a.x + b.x - 2. * mid).abs() < 0.25 * (b.x - a.x)
                    && b.x - a.x > 0.1 * tall
                    && (0.03..0.45).contains(&((a.z - lo.z) / tall))
                    && b.z - a.z > 0.05 * tall
                    // Two hands reach as low, with nothing between them.
                    && crossing(d, a.z) < a.z + 0.08 * tall
            })
        };
        let (hem, rest): (Vec<_>, Vec<_>) = items.iter().partition(|i| hangs(&i.1));
        if hem.is_empty() {
            return None;
        }
        // Legs stand apart up to the lowest thing that crosses the middle.
        let foot = lo.z + 0.12 * tall;
        let mut fork = f32::INFINITY;
        let mut feet = [false; 2];
        // Front and back paws stand far apart, a shoe is short.
        let mut long = (f32::INFINITY, f32::NEG_INFINITY);
        let legs = bare.map_or_else(|| rest.iter().map(|i| &i.1).collect(), Vec::from_iter);
        for d in legs {
            fork = fork.min(crossing(d, foot));
            for p in &d.mesh.positions {
                let p = d.matrix.transform_point3((*p).into());
                if p.z < foot {
                    feet[usize::from(p.x > mid)] = true;
                    long = (long.0.min(p.y), long.1.max(p.y));
                }
            }
        }
        if feet != [true; 2]
            || long.1 - long.0 > 0.4 * tall
            || !(0.2..0.62).contains(&((fork - lo.z) / tall))
        {
            return None;
        }
        let draws: Vec<Draw> = hem.iter().map(|i| i.1.clone()).collect();
        Some(Self {
            ids: hem.iter().map(|i| i.0.clone()).collect(),
            tree: Tree::new(&draws).ok()?,
            fork,
            ground: lo.z,
            mid,
            tall,
            half: 0.,
            hips: 0,
            legs: Default::default(),
        })
    }
    /// The part as the fit should see it, without what hangs below the hips.
    pub fn lifted(&self, id: &str, d: &Draw) -> Draw {
        if !self.own(id) {
            return d.clone();
        }
        let (place, back) = (d.matrix, d.matrix.inverse());
        let mut mesh = (*d.mesh).clone();
        for p in &mut mesh.positions {
            let mut q = place.transform_point3((*p).into());
            if q.z < self.fork {
                q.z = self.fork;
                *p = back.transform_point3(q).into();
            }
        }
        Draw {
            mesh: Arc::new(mesh),
            ..d.clone()
        }
    }
    /// Now that there are joints. False for a body that does not walk upright.
    pub fn joints(&mut self, plan: &Plan, bones: &[Bone]) -> bool {
        let leg = |side: Side| plan.legs.iter().find(|l| l.side == side);
        let [Some(l), Some(r)] = [Side::Left, Side::Right].map(leg) else {
            return false;
        };
        self.hips = plan.hips as u16;
        self.legs = [l, r].map(|l| [l.bones[0] as u16, l.bones[1] as u16]);
        // Thighs that touch hide where the legs begin.
        let hip = bones[l.bones[0]].at.z.min(bones[r.bones[0]].at.z);
        self.fork = self.fork.max(hip - 0.04 * self.tall);
        let [a, b] = [l, r].map(|l| bones[l.bones[0]].at.x);
        self.mid = (a + b) * 0.5;
        self.half = ((a - b) * 0.5).abs().max(1e-6);
        plan.legs.len() == 2
    }
    /// Whether a part is cloth of this kind or sits on it, like its buttons.
    pub fn holds(&self, id: &str, d: &Draw) -> bool {
        if self.own(id) {
            return true;
        }
        let Some((lo, hi)) = d.world_bounds() else {
            return false;
        };
        if hi.z > self.fork + 0.1 * self.tall || lo.z < self.ground + 0.04 * self.tall {
            return false;
        }
        let points = &d.mesh.positions;
        let step = (points.len() / 60).max(1);
        let on = |p: &[f32; 3]| {
            let p = d.matrix.transform_point3((*p).into());
            self.tree
                .nearest(p, None, 0.016 * self.tall)
                .is_some_and(|n| n.flat.dot(p - n.point) > -0.004 * self.tall)
        };
        let all = points.iter().step_by(step);
        let n = all.clone().count();
        all.filter(|p| on(p)).count() * 10 >= n * 9
    }
    /// Shares of a point of the cloth and how much they count there.
    pub fn share(&self, p: Vec3) -> (f32, [(u16, f32); 5]) {
        let t = (self.fork - p.z) / (self.fork - self.ground).max(1e-9);
        // Over the knee it follows the leg, lower down it hangs again.
        let thigh = smooth(-0.05, 0.3, t) - 0.76 * smooth(0.42, 0.82, t);
        let shin = 0.72 * smooth(0.42, 0.82, t);
        let left = smooth(-0.62, 0.62, (p.x - self.mid) / self.half);
        let [[lu, ll], [ru, rl]] = self.legs;
        (
            smooth(-0.04, 0.12, t),
            [
                (self.hips, 1. - thigh - shin),
                (lu, thigh * left),
                (ru, thigh * (1. - left)),
                (ll, shin * left),
                (rl, shin * (1. - left)),
            ],
        )
    }
    /// The hanging parts themselves.
    pub fn own(&self, id: &str) -> bool {
        self.ids.iter().any(|i| i == id)
    }
}
