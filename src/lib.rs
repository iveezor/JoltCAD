use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    /// RGB bytes, or one byte per pixel for scalar surface channels.
    pub rgb: Vec<u8>,
}
impl Texture {
    pub fn is_grayscale(&self) -> bool {
        self.rgb.len() == self.width as usize * self.height as usize
    }
    /// Compact a decoded scalar map, retaining the red component.
    pub(crate) fn compact_red(&mut self) {
        self.rgb = self.rgb.iter().step_by(3).copied().collect();
    }
}

/// Linear data channels, independent of the sRGB albedo. A map replaces
/// the corresponding scalar. Normal maps are tangent-space, +Y up.
#[derive(Clone, Debug, Default)]
pub struct SurfaceMaps {
    /// Preserve the artist-authored UV contract of the pbr command.
    pub fixed_uv: bool,
    pub roughness: Option<Arc<Texture>>,
    pub metallic: Option<Arc<Texture>>,
    pub normal: Option<Arc<Texture>>,
}

impl SurfaceMaps {
    pub(crate) fn keys(&self) -> [Option<*const Texture>; 3] {
        [&self.roughness, &self.metallic, &self.normal].map(|x| x.as_ref().map(Arc::as_ptr))
    }
    pub(crate) fn active(&self) -> bool {
        self.roughness.is_some() || self.metallic.is_some() || self.normal.is_some()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Subsurface {
    pub weight: f32,
    pub radius: f32,
    pub tint: [f32; 3],
}
impl Subsurface {
    pub(crate) fn key(self) -> [u32; 5] {
        let [r, g, b] = self.tint;
        [self.weight, self.radius, r, g, b].map(f32::to_bits)
    }
}

#[derive(Clone, Debug)]
pub struct Material {
    pub subsurface: Subsurface,
    pub color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub texture: Option<Arc<Texture>>,
    pub maps: SurfaceMaps,
}

impl Material {
    pub(crate) fn channels(&self) -> [Option<&Arc<Texture>>; 4] {
        [
            self.texture.as_ref(),
            self.maps.roughness.as_ref(),
            self.maps.metallic.as_ref(),
            self.maps.normal.as_ref(),
        ]
    }
}

#[derive(Clone, Debug)]
pub struct Draw {
    pub mesh: Arc<Mesh>,
    pub matrix: glam::Mat4,
    pub mat: Material,
}

pub mod exchange;
pub mod geometry;
pub mod kits;
#[doc(hidden)]
pub mod presence;
pub mod projects;
mod rays;
mod region;
mod scene;
mod surface;
pub mod update;
pub mod view;
pub use scene::Scene;
pub mod session;
pub use scene::help;
pub mod atlas;
pub mod delivery;
pub mod optimize;
pub mod rig;
pub mod studio;

pub mod effects;
pub mod studio_bridge;
