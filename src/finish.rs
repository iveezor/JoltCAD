//! Optional optical channels. Plain materials do not allocate a finish.
use crate::Texture;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alpha {
    #[default]
    Opaque,
    Blend,
    Mask,
}
#[derive(Clone, Debug)]
pub struct Finish {
    /// Scene-linear RGB. The independent scalar may exceed one.
    pub emission: [f32; 3],
    pub strength: f32,
    pub emitter: Option<Arc<Texture>>,
    pub alpha: Alpha,
    pub cutoff: f32,
    pub opacity: f32,
    pub transmission: f32,
    pub ior: f32,
    pub thickness: f32,
    pub thickness_map: Option<Arc<Texture>>,
    pub attenuation: [f32; 3],
    pub distance: f32,
    pub anisotropy: f32,
    /// Rotation relative to the UV tangent in radians.
    pub angle: f32,
    pub brush: Option<Arc<Texture>>,
    pub polish: Option<Arc<Texture>>,
    pub coat: f32,
    pub coat_rough: f32,
    pub coat_normal: Option<Arc<Texture>>,
    pub coat_map: Option<Arc<Texture>>,
    pub scatter: [f32; 3],
    pub membrane: f32,
    pub sheen: [f32; 3],
    pub sheen_rough: f32,
    pub iridescence: f32,
    pub film_nm: f32,
    pub flakes: f32,
    pub grain: f32,
    /// World-space triplanar repeats per metre, zero selects authored UVs.
    pub triplanar: f32,
}
impl Default for Finish {
    fn default() -> Self {
        Self {
            emission: [0.; 3],
            strength: 0.,
            emitter: None,
            alpha: Alpha::Opaque,
            cutoff: 0.5,
            opacity: 1.,
            transmission: 0.,
            ior: 1.5,
            thickness: 0.,
            thickness_map: None,
            attenuation: [1.; 3],
            distance: 1.,
            anisotropy: 0.,
            angle: 0.,
            brush: None,
            polish: None,
            coat: 0.,
            coat_rough: 0.12,
            coat_normal: None,
            coat_map: None,
            scatter: [0.; 3],
            membrane: 0.,
            sheen: [0.; 3],
            sheen_rough: 0.5,
            iridescence: 0.,
            film_nm: 400.,
            flakes: 0.,
            grain: 800.,
            triplanar: 0.,
        }
    }
}
impl Finish {
    pub fn channels(&self) -> [Option<&Arc<Texture>>; 6] {
        [
            &self.emitter,
            &self.thickness_map,
            &self.brush,
            &self.polish,
            &self.coat_normal,
            &self.coat_map,
        ]
        .map(Option::as_ref)
    }
    pub fn textures(&self) -> impl Iterator<Item = &Arc<Texture>> {
        self.channels().into_iter().flatten()
    }
    pub fn needs_tangents(&self) -> bool {
        self.anisotropy > 0. || self.brush.is_some() || self.coat_normal.is_some()
    }
    pub fn transparent(&self) -> bool {
        self.transmission > 0.
            || self.membrane > 0.
            || (self.alpha != Alpha::Opaque && self.opacity < 1.)
    }
    /// Stable and independent of allocation addresses. Hash image bytes separately.
    pub fn factors(&self) -> [f32; 32] {
        let [r, g, b] = self.emission;
        let [x, y, z] = self.attenuation;
        let [a, c, d] = self.scatter;
        let [u, v, w] = self.sheen;
        [
            r,
            g,
            b,
            self.strength,
            self.alpha as u8 as f32,
            self.cutoff,
            self.opacity,
            self.transmission,
            self.ior,
            self.thickness,
            x,
            y,
            z,
            self.distance,
            self.anisotropy,
            self.angle,
            self.coat,
            self.coat_rough,
            a,
            c,
            d,
            self.membrane,
            u,
            v,
            w,
            self.sheen_rough,
            self.iridescence,
            self.film_nm,
            self.flakes,
            self.grain,
            self.triplanar,
            self.channels()
                .iter()
                .enumerate()
                .fold(0u8, |acc, (i, t)| acc | ((t.is_some() as u8) << i)) as f32,
        ]
    }
    pub(crate) fn validate(&self) -> Result<(), String> {
        let unit = |x: f32| (0.0..=1.).contains(&x);
        if !self.factors().into_iter().all(f32::is_finite)
            || !self
                .emission
                .into_iter()
                .chain(self.attenuation)
                .chain(self.sheen)
                .chain([
                    self.cutoff,
                    self.opacity,
                    self.transmission,
                    self.anisotropy,
                    self.coat,
                    self.coat_rough,
                    self.membrane,
                    self.sheen_rough,
                    self.iridescence,
                    self.flakes,
                ])
                .all(unit)
            || !(1.0..=4.).contains(&self.ior)
            || !(0.0..=10000.).contains(&self.strength)
            || self.thickness < 0.
            || self.distance <= 0.
            || self.grain <= 0.
            || self.triplanar < 0.
            || self.scatter.iter().any(|&s| s < 0.)
            || self.film_nm < 0.
        {
            return Err("invalid finish factors".into());
        }
        Ok(())
    }
}
