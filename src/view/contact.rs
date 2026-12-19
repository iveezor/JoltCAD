//! A soft contact shadow on the dominant horizontal surface in a placed view.
//! Find the receiver from visible depth samples, so raised platforms, rugs and
//! rooms above the ground floor don't require scene tags or extra meshes.
use super::{Draw, Frame, Hit, SIDE, Shade, blur, raster};
use glam::{Vec2, Vec3, vec2};

pub(super) struct Contact {
    shade: Shade,
    height: f32,
    fade: f32,
}

impl Contact {
    pub(super) fn new(
        draws: &[Draw],
        frame: &Frame,
        hits: &[Hit],
        w: usize,
        h: usize,
        center: Vec3,
    ) -> Option<Self> {
        let range = frame.extent;
        let band = range * 0.0018;
        let mut floor = [0u16; 1024];
        for y in (h * 2 / 3..h).step_by((h / 48).max(1)) {
            for x in (0..w).step_by((w / 64).max(1)) {
                let hit = hits[y * w + x];
                if !hit.z.is_finite() {
                    continue;
                }
                let plane = frame.image_plane(vec2(x as f32, y as f32));
                let z = frame.relative(plane, hit.z).z + frame.center.z;
                let raw = ((z - center.z) / band + 512.).round();
                if raw >= 0. && raw < floor.len() as f32 {
                    floor[raw as usize] += 1;
                }
            }
        }
        let (i, &votes) = floor.iter().enumerate().max_by_key(|&(_, v)| v)?;
        if votes < 48 {
            return None;
        }
        let height = (i as f32 - 512.) * band + center.z;
        let scale = SIDE as f32 * 0.94 / range;
        let origin = Vec2::splat(SIDE as f32 * 0.5) - center.truncate() * scale;
        let mut low = vec![f32::INFINITY; SIDE * SIDE];
        // Look up from the floor. Omit the floor itself, ignore the roof and
        // retain small gaps, for example between a wheel and a rail.
        raster(
            draws,
            SIDE,
            &mut low,
            0.,
            |p| (p.truncate() * scale + origin).extend((p.z - height) / range),
            |pixel, _, _, z, _, _| {
                if z > 0.0026 {
                    *pixel = pixel.min(z);
                }
            },
        );
        let mut tight = low.iter().map(|z| (-z * 68.).exp()).collect::<Vec<_>>();
        for v in &mut low {
            *v = (-*v * 24.).exp();
        }
        blur(&mut tight, 2);
        blur(&mut low, 7);
        for (a, b) in low.iter_mut().zip(tight) {
            *a = (*a * 0.51 + b * 0.67).min(1.);
        }
        Some(Self {
            shade: Shade {
                mask: low,
                scale,
                origin,
            },
            height,
            fade: band * 2.,
        })
    }
    pub(super) fn visibility(&self, pos: Vec3, nz: f32) -> f32 {
        let dz = (pos.z - self.height).abs();
        if dz >= self.fade || nz <= 0. {
            return 1.;
        }
        (1. - self.shade.sample(pos.truncate()) * nz * (1. - dz / self.fade)).max(0.)
    }
}
