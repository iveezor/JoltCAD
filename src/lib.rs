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
    pub rgb: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Material {
    pub color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub texture: Option<Arc<Texture>>,
    /// Linear RGB, tangent space, glTF +Y.
    pub normal: Option<Arc<Texture>>,
    /// Linear G roughness, B metallic. Factors multiply the corresponding channel.
    pub packed: Option<Arc<Texture>>,
}

#[derive(Clone, Debug)]
pub struct Draw {
    pub mesh: Arc<Mesh>,
    pub matrix: glam::Mat4,
    pub mat: Material,
}

impl Material {
    pub(crate) fn images(&self) -> [Option<&Arc<Texture>>; 3] {
        [
            self.texture.as_ref(),
            self.normal.as_ref(),
            self.packed.as_ref(),
        ]
    }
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
