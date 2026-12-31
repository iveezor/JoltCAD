use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub(crate) fn storage(&self) -> usize {
        (self.positions.capacity() + self.normals.capacity()) * 12
            + self.uvs.capacity() * 8
            + self.indices.capacity() * 4
    }
    pub(crate) fn bounds(&self, matrix: Option<glam::Mat4>) -> Option<(glam::Vec3, glam::Vec3)> {
        let mut lo = glam::Vec3::splat(f32::INFINITY);
        let mut hi = glam::Vec3::splat(f32::NEG_INFINITY);
        for &p in &self.positions {
            let v = glam::Vec3::from(p);
            let q = matrix.map_or(v, |m| m.transform_point3(v));
            lo = lo.min(q);
            hi = hi.max(q);
        }
        lo.x.is_finite().then_some((lo, hi))
    }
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
    /// The same picture at half the size.
    pub(crate) fn halved(&self) -> Self {
        let bytes = if self.is_grayscale() { 1 } else { 3 };
        let (w, h) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let row = self.width as usize * bytes;
        let mut rgb = Vec::with_capacity(w as usize * h as usize * bytes);
        for y in 0..h as usize {
            for x in 0..w as usize {
                let at = 2 * (y * row + x * bytes);
                rgb.extend((0..bytes).map(|c| {
                    let sum: u16 = [0, bytes, row, row + bytes]
                        .map(|d| u16::from(self.rgb[at + d + c]))
                        .iter()
                        .sum();
                    ((sum + 2) / 4) as u8
                }));
            }
        }
        Self {
            width: w,
            height: h,
            rgb,
        }
    }
    /// Compact a decoded scalar map, retaining the red component.
    pub(crate) fn compact_red(&mut self) {
        if self.is_grayscale() {
            return;
        }
        let n = self.rgb.len() / 3;
        for i in 0..n {
            self.rgb[i] = self.rgb[3 * i];
        }
        self.rgb.truncate(n);
        self.rgb.shrink_to_fit();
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
    /// Stable journal material ID. None for anonymous library materials.
    pub name: Option<Arc<str>>,
    pub finish: Option<Arc<Finish>>,
    pub subsurface: Subsurface,
    pub color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub texture: Option<Arc<Texture>>,
    pub maps: SurfaceMaps,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            name: None,
            finish: None,
            color: [0.65; 3],
            metallic: 0.,
            roughness: 0.48,
            texture: None,
            maps: SurfaceMaps::default(),
            subsurface: Subsurface::default(),
        }
    }
}
impl Material {
    pub fn textures(&self) -> impl Iterator<Item = &Arc<Texture>> {
        self.channels()
            .into_iter()
            .flatten()
            .chain(self.finish.iter().flat_map(|f| f.textures()))
    }
    /// Put another picture in the place of this one.
    pub(crate) fn swap(&mut self, old: &Arc<Texture>, new: &Arc<Texture>) {
        let own = [
            &mut self.texture,
            &mut self.maps.roughness,
            &mut self.maps.metallic,
            &mut self.maps.normal,
        ];
        let put = |t: &mut Option<Arc<Texture>>| {
            if t.as_ref().is_some_and(|t| Arc::ptr_eq(t, old)) {
                *t = Some(new.clone());
            }
        };
        own.into_iter().for_each(put);
        if let Some(f) =
            (self.finish.as_mut()).filter(|f| f.textures().any(|t| Arc::ptr_eq(t, old)))
        {
            let f = Arc::make_mut(f);
            [
                &mut f.emitter,
                &mut f.thickness_map,
                &mut f.brush,
                &mut f.polish,
                &mut f.coat_normal,
                &mut f.coat_map,
                &mut f.cutout,
            ]
            .into_iter()
            .for_each(put);
        }
    }
    pub(crate) fn needs_tangents(&self) -> bool {
        self.maps.normal.is_some() || self.finish.as_ref().is_some_and(|f| f.needs_tangents())
    }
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

impl Draw {
    pub(crate) fn world_bounds(&self) -> Option<(glam::Vec3, glam::Vec3)> {
        self.mesh.bounds(Some(self.matrix))
    }
    pub(crate) fn normal_matrix(&self) -> glam::Mat3 {
        let m = glam::Mat3::from_mat4(self.matrix);
        if m.determinant().abs() > 1e-12 {
            m.inverse().transpose()
        } else {
            glam::Mat3::IDENTITY
        }
    }
    pub(crate) fn tri_world(&self, tri: usize) -> [glam::Vec3; 3] {
        let base = tri * 3;
        [0, 1, 2].map(|k| {
            self.matrix.transform_point3(glam::Vec3::from(
                self.mesh.positions[self.mesh.indices[base + k] as usize],
            ))
        })
    }
    pub(crate) fn holed(&self) -> bool {
        self.mat.finish.as_ref().is_some_and(|f| f.holed())
    }
    /// Whether the surface has no hole at this point of a triangle.
    pub(crate) fn there(&self, face: usize, a: f32, b: f32, c: f32) -> bool {
        let Some(f) = &self.mat.finish else {
            return true;
        };
        let uv = self.tri_uvs(face);
        f.cover(f.cut_at(uv[0] * a + uv[1] * b + uv[2] * c)) > 0.
    }
    pub(crate) fn tri_uvs(&self, tri: usize) -> [glam::Vec2; 3] {
        let base = tri * 3;
        [0, 1, 2].map(|k| glam::Vec2::from(self.mesh.uvs[self.mesh.indices[base + k] as usize]))
    }
    pub(crate) fn face_normal(&self, tri: usize) -> glam::Vec3 {
        let [a, b, c] = self.tri_world(tri);
        (b - a).cross(c - a).normalize_or_zero()
    }
}

#[doc(hidden)]
pub mod media;
#[doc(hidden)]
pub mod parse;

mod finish;
pub use finish::{Alpha, Finish};
pub mod exchange;
pub mod geometry;
mod jpeg;
pub mod kits;
pub mod operation;
#[doc(hidden)]
pub mod presence;
pub mod projects;
mod rays;
mod region;
#[doc(hidden)]
pub mod resources;
mod scene;
mod surface;
pub mod update;
pub mod view;
pub use scene::Scene;
#[cfg(feature = "command-audit")]
#[doc(hidden)]
pub use scene::observe_commands;
pub mod session;
pub use scene::{capabilities, help, manual, untold};
pub mod atlas;
pub mod delivery;
pub mod optimize;
pub mod rig;
pub mod studio;

pub mod effects;
pub mod studio_bridge;
