//! Ordered transparent solids along a single ray. The common air or single
//! pane case requires no heap allocation. The ray bounce limit bounds depth.
use super::{Finish, Surface, Vec3};

struct Volume<'a> {
    id: usize,
    finish: &'a Finish,
    scale: f32,
}

#[derive(Default)]
pub(in crate::view) struct Media<'a> {
    active: Option<Volume<'a>>,
    parents: Vec<Volume<'a>>,
}

impl<'a> Media<'a> {
    // Return n_inside / n_outside. The direction of travel determines
    // which way to apply the ratio in Snell's law.
    pub(in crate::view) fn ratio(&self, id: usize, s: &Surface<'_>, entering: bool) -> f32 {
        let Some(ref active) = self.active else {
            return s.f.ior;
        };
        if entering {
            s.f.ior / active.finish.ior
        } else if active.id == id {
            active.finish.ior / self.parents.last().map_or(1., |v| v.finish.ior)
        } else {
            // Overlapping solids: leaving a non-current volume does not
            // change the most recently entered medium.
            1.
        }
    }

    pub(in crate::view) fn through(&mut self, id: usize, s: &Surface<'a>, entering: bool) {
        if !entering {
            if self.active.as_ref().is_some_and(|v| v.id == id) {
                self.active = self.parents.pop();
            } else if let Some(i) = self.parents.iter().rposition(|v| v.id == id) {
                self.parents.remove(i);
            }
        } else if s.thickness > 0. && s.opacity > 0. && s.through() > 0. {
            let inner = Volume {
                id,
                finish: s.f,
                scale: s.thickness_scale,
            };
            if let Some(previous) = self.active.replace(inner) {
                self.parents.push(previous);
            }
        }
    }

    pub(in crate::view) fn attenuation(&self, distance: f32) -> Vec3 {
        let Some(ref v) = self.active else {
            return Vec3::ONE;
        };
        let d = if distance.is_finite() {
            distance.max(0.)
        } else {
            v.finish.thickness
        };
        absorb(v.finish, d * v.scale)
    }
}

pub(super) fn absorb(f: &Finish, length: f32) -> Vec3 {
    let power = length / f.distance;
    Vec3::from(f.attenuation).map(|x| x.max(1e-8).powf(power))
}
