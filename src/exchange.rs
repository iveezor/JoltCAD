//! Self-contained glTF 2.0. Draws can share their geometry even when their materials differ.
pub(crate) mod fbx;
mod finishes;
mod metadata;
use metadata::{Accessor, MeshRecord, Node, View};
mod panels;
use crate::parse::y_up;
use crate::{Draw, Material, Mesh, SurfaceMaps, Texture};
use glam::{Mat4, Vec3, Vec4};
pub(crate) use panels::Panel;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;
const FLOAT: u32 = 5126;
const UNSIGNED_SHORT: u32 = 5123;
const UNSIGNED_INT: u32 = 5125;

// Conjugate node transforms by the same -90 degree X rotation (parse::y_up)
// so imported local axes and object origins are preserved too.

fn node_matrix(matrix: Mat4) -> Result<[f32; 16], String> {
    let [x, y, z, w] = matrix.transpose().w_axis.to_array();
    if !matrix.is_finite() || [x, y, z, w] != [0., 0., 0., 1.] {
        return Err("expected finite affine transform".into());
    }
    let axis = |axis: Vec4| axis.truncate().try_normalize().ok_or("singular transform");
    let (a, b, c) = (
        axis(matrix.x_axis)?,
        axis(matrix.y_axis)?,
        axis(matrix.z_axis)?,
    );
    if a.dot(b).abs().max(a.dot(c).abs()).max(b.dot(c).abs()) > 1e-5 {
        return Err("glTF requires a transform without shear".into());
    }
    let basis = Mat4::from_cols(Vec4::X, -Vec4::Z, Vec4::Y, Vec4::W);
    Ok((basis * matrix * basis.transpose()).to_cols_array())
}

// Keep the shared accessor indices here. Caching a JSON object would
// clone its full attribute tree for every primitive and material.
#[derive(Clone, Copy)]
struct Geometry {
    position: usize,
    normal: usize,
    uv: usize,
    indices: usize,
    tangent: Option<usize>,
}

#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<View>,
    accessors: Vec<Accessor>,
    /// Large pictures as JPEG.
    light: bool,
}

impl Buffer {
    fn view(&mut self, start: usize, target: Option<u32>) -> usize {
        let index = self.views.len();
        self.views.push(View {
            start,
            len: self.bytes.len() - start,
            target,
        });
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        index
    }

    fn floats<const N: usize>(
        &mut self,
        values: impl ExactSizeIterator<Item = [f32; N]>,
        bounds: bool,
    ) -> Result<usize, String> {
        let start = self.bytes.len();
        let count = values.len();
        let len = count.saturating_mul(4 * N);
        self.bytes
            .try_reserve(len)
            .map_err(|_| "insufficient memory for mesh attributes")?;
        self.bytes.resize(start + len, 0);
        // All channels have an exact row count. Fill the reserved range in
        // one pass, without a capacity check for every scalar or vertex.
        let (mut min, mut max) = ([f32::INFINITY; N], [f32::NEG_INFINITY; N]);
        let mut valid = true;
        for (dest, row) in self.bytes[start..].chunks_exact_mut(4 * N).zip(values) {
            for (i, v) in row.into_iter().enumerate() {
                valid &= v.is_finite();
                if bounds {
                    min[i] = min[i].min(v);
                    max[i] = max[i].max(v);
                }
            }
            #[cfg(target_endian = "little")]
            dest.copy_from_slice(bytemuck::cast_slice(&row));
            #[cfg(target_endian = "big")]
            for (out, v) in dest.as_chunks_mut::<4>().0.iter_mut().zip(row) {
                *out = v.to_le_bytes();
            }
        }
        if !valid {
            return Err("non-finite mesh attribute".into());
        }
        let view = self.view(start, Some(ARRAY_BUFFER));
        let index = self.accessors.len();
        let kind = match N {
            2 => "VEC2",
            3 => "VEC3",
            4 => "VEC4",
            _ => return Err("unsupported GLB attribute".into()),
        };
        let bounds = if bounds {
            if N != 3 {
                return Err("GLB position bounds require a VEC3".into());
            }
            Some(([min[0], min[1], min[2]], [max[0], max[1], max[2]]))
        } else {
            None
        };
        self.accessors.push(Accessor {
            view,
            component: FLOAT,
            count,
            kind,
            bounds,
        });
        Ok(index)
    }

    fn geometry(&mut self, mesh: &Mesh) -> Result<Geometry, String> {
        let n = mesh.positions.len();
        // Reject invalid indices before allocating the attribute streams.
        let largest = mesh.indices.iter().copied().max().unwrap_or(u32::MAX);
        if n == 0
            || mesh.normals.len() != n
            || mesh.uvs.len() != n
            || !mesh.indices.len().is_multiple_of(3)
            || largest as usize >= n
            || largest == u32::MAX
        {
            return Err("invalid triangle mesh or attribute lengths".into());
        }
        let stride = if n <= u16::MAX as usize { 2 } else { 4 };
        let bytes = n
            .saturating_mul(32)
            .saturating_add(mesh.indices.len().saturating_mul(stride));
        self.bytes
            .try_reserve(bytes)
            .map_err(|_| "insufficient memory for mesh attributes")?;
        let pos = self.floats(
            mesh.positions.iter().map(|&p| y_up(p.into()).to_array()),
            true,
        )?;
        let norm = self.floats(
            mesh.normals
                .iter()
                .map(|&v| y_up(Vec3::from(v).try_normalize().unwrap_or(Vec3::NAN)).to_array()),
            false,
        )?;
        let uv = self.floats(mesh.uvs.iter().copied(), false)?;
        let start = self.bytes.len();
        // glTF reserves the all-ones index at every bit width.
        let component_type = if n <= u16::MAX as usize {
            self.bytes.resize(start + mesh.indices.len() * 2, 0);
            let (rows, _) = self.bytes[start..].as_chunks_mut::<2>();
            for (out, &i) in rows.iter_mut().zip(&mesh.indices) {
                *out = (i as u16).to_le_bytes();
            }
            UNSIGNED_SHORT
        } else {
            #[cfg(target_endian = "little")]
            self.bytes
                .extend_from_slice(bytemuck::cast_slice(&mesh.indices));
            #[cfg(target_endian = "big")]
            for i in &mesh.indices {
                self.bytes.extend_from_slice(&i.to_le_bytes());
            }
            UNSIGNED_INT
        };
        let view = self.view(start, Some(ELEMENT_ARRAY_BUFFER));
        let indices = self.accessors.len();
        self.accessors.push(Accessor {
            view,
            component: component_type,
            count: mesh.indices.len(),
            kind: "SCALAR",
            bounds: None,
        });
        Ok(Geometry {
            position: pos,
            normal: norm,
            uv,
            indices,
            tangent: None,
        })
    }

    fn image(&mut self, texture: &Texture) -> Result<Value, String> {
        let (w, h) = (texture.width, texture.height);
        let len = (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(3));
        if w == 0 || h == 0 || len != Some(texture.rgb.len()) {
            return Err("invalid RGB texture size".into());
        }
        self.png(w, h, png::ColorType::Rgb, &texture.rgb)
    }

    fn png(&mut self, w: u32, h: u32, color: png::ColorType, data: &[u8]) -> Result<Value, String> {
        let start = self.bytes.len();
        if self.light && color == png::ColorType::Rgb && w.min(h) >= 256 {
            let bytes = crate::jpeg::encode(w as usize, h as usize, data, 89);
            self.bytes.extend(bytes);
            let view = self.view(start, None);
            return Ok(json!({"bufferView":view,"mimeType":"image/jpeg"}));
        }
        {
            let mut encoder = png::Encoder::new(&mut self.bytes, w, h);
            encoder.set_color(color);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_compression(png::Compression::Fast);
            let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
            writer.write_image_data(data).map_err(|e| e.to_string())?;
            writer.finish().map_err(|e| e.to_string())?;
        }
        let view = self.view(start, None);
        Ok(json!({"bufferView":view,"mimeType":"image/png"}))
    }
}

// Arcs remain alive throughout export. Pointer identity is only a cache key,
// never written to the file. Dense indices follow first-use order.
type ImageKey = Option<*const Texture>;
type MaterialKey = (
    [u32; 5],
    [ImageKey; 4],
    [u32; 5],
    Option<Arc<str>>,
    Option<*const crate::Finish>,
);
#[derive(Default)]
struct Export {
    buffer: Buffer,
    geometry: HashMap<*const Mesh, Geometry>,
    material_ids: HashMap<MaterialKey, usize>,
    packed_ids: HashMap<[ImageKey; 3], usize>,
    sidecars: Option<HashMap<*const Texture, usize>>,
    image_ids: HashMap<*const Texture, usize>,
    cut_ids: HashMap<(ImageKey, *const Texture), usize>,
    mesh_ids: HashMap<(*const Mesh, usize), usize>,
    nodes: Vec<Node>,
    meshes: Vec<MeshRecord>,
    materials: Vec<Value>,
    images: Vec<Value>,
    panel_start: Option<usize>,
}

impl Export {
    fn image_id(&mut self, tex: &Arc<Texture>) -> Result<usize, String> {
        let key = Arc::as_ptr(tex);
        if let Some(&i) = self.image_ids.get(&key) {
            return Ok(i);
        }
        let i = self.images.len();
        self.images.push(self.buffer.image(tex)?);
        self.image_ids.insert(key, i);
        Ok(i)
    }
    /// Color with the cutout in its fourth channel.
    fn cut_id(
        &mut self,
        color: Option<&Arc<Texture>>,
        cut: &Arc<Texture>,
    ) -> Result<usize, String> {
        let key = (color.map(Arc::as_ptr), Arc::as_ptr(cut));
        if let Some(&i) = self.cut_ids.get(&key) {
            return Ok(i);
        }
        let (w, h, rgba) = crate::finish::with_alpha(color.map(Arc::as_ref), cut)?;
        let i = self.images.len();
        self.images
            .push(self.buffer.png(w, h, png::ColorType::Rgba, &rgba)?);
        self.cut_ids.insert(key, i);
        Ok(i)
    }
    fn packed(
        &mut self,
        maps: &SurfaceMaps,
        polish: Option<&Arc<Texture>>,
    ) -> Result<usize, String> {
        let [rough, metal, _] = maps.keys();
        let key = [rough, metal, polish.map(Arc::as_ptr)];
        if let Some(&i) = self.packed_ids.get(&key) {
            return Ok(i);
        }
        let src = maps
            .roughness
            .as_ref()
            .or(maps.metallic.as_ref())
            .or(polish)
            .ok_or("no material data")?;
        let (w, h) = (src.width, src.height);
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
            return Err("invalid data texture size".into());
        }
        let len = (w * h * 3) as usize;
        let mut rgb = vec![255; len];
        for (channel, tex) in [(1, &maps.roughness), (2, &maps.metallic)] {
            if let Some(t) = tex {
                if t.width != w || t.height != h || (!t.is_grayscale() && t.rgb.len() != len) {
                    return Err("data texture shape mismatch".into());
                }
                for (dst, source) in rgb
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .zip(t.rgb.iter().step_by(if t.is_grayscale() { 1 } else { 3 }))
                {
                    dst[channel] = *source;
                }
            }
        }
        // Bake the polish multiplier into G, leaving the original scalar
        // factor in the material when there is no roughness map. Keep the
        // polish input in the cache key, never a transient derived image.
        if let Some(t) = polish {
            if t.width == 0
                || t.height == 0
                || t.width > 4096
                || t.height > 4096
                || (!t.is_grayscale() && t.rgb.len() != (t.width * t.height * 3) as usize)
            {
                return Err("invalid polish map".into());
            }
            for (i, p) in rgb.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let x = if (w, h) == (t.width, t.height) {
                    t.rgb[if t.is_grayscale() { i } else { i * 3 }] as f32 / 255.
                } else {
                    let uv =
                        glam::vec2((i % w as usize) as f32 + 0.5, (i / w as usize) as f32 + 0.5)
                            / glam::vec2(w as f32, h as f32);
                    crate::view::sample_map(t, uv, false).x
                };
                p[1] = (p[1] as f32 * (1. - 0.9 * x)).round() as u8;
            }
        }
        let i = self.images.len();
        self.images
            .push(self.buffer.png(w, h, png::ColorType::Rgb, &rgb)?);
        self.packed_ids.insert(key, i);
        Ok(i)
    }

    fn material(&mut self, material: &Material) -> Result<usize, String> {
        let [r, g, b] = material.color;
        let factors = [r, g, b, material.metallic, material.roughness];
        if !factors.iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err("invalid PBR factors, expected 0 to 1".into());
        }
        let key = (
            factors.map(f32::to_bits),
            material.channels().map(|t| t.map(Arc::as_ptr)),
            material.subsurface.key(),
            material.name.clone(),
            material.finish.as_ref().map(Arc::as_ptr),
        );
        if let Some(&i) = self.material_ids.get(&key) {
            return Ok(i);
        }
        let maps = &material.maps;
        let metal = if maps.metallic.is_some() {
            1.
        } else {
            material.metallic
        };
        let rough = if maps.roughness.is_some() {
            1.
        } else {
            material.roughness
        };
        let mut pbr =
            json!({"baseColorFactor":[r,g,b,1.0],"metallicFactor":metal,"roughnessFactor":rough});
        let cut = material.finish.as_ref().and_then(|f| f.cutout.as_ref());
        if let Some(cut) = cut {
            let i = self.cut_id(material.texture.as_ref(), cut)?;
            pbr["baseColorTexture"] = json!({"index":i});
        } else if let Some(t) = &material.texture {
            pbr["baseColorTexture"] = json!({"index":self.image_id(t)?});
        }
        let polish = material.finish.as_ref().and_then(|f| f.polish.as_ref());
        if maps.roughness.is_some() || maps.metallic.is_some() || polish.is_some() {
            pbr["metallicRoughnessTexture"] = json!({"index":self.packed(maps,polish)?});
        }
        let mut value = json!({"pbrMetallicRoughness":pbr});
        if let Some(t) = &maps.normal {
            value["normalTexture"] = json!({"index":self.image_id(t)?});
        }
        // Studio consumes separate linear PNGs. Keep their first-use order
        // independent of glTF's packed channels, including mixed scenes.
        if let Some(ids) = &mut self.sidecars {
            let [base, rough, metal, normal] = material.channels().map(|tex| {
                tex.map(|arc| {
                    let n = ids.len() + 1;
                    *ids.entry(Arc::as_ptr(arc)).or_insert(n)
                })
            });
            value["extras"] =
                json!({"joltMaps":{"color":base,"rough":rough,"metal":metal,"normal":normal}});
        }
        if let Some(name) = &material.name {
            value["name"] = json!(&**name);
            value["extras"]["joltMaterialId"] = json!(&**name);
        }
        if let Some(f) = &material.finish {
            self.optical(&mut value, f)?;
        }
        let s = material.subsurface;
        if s.weight > 0. {
            value["extras"]["joltSubsurface"] =
                json!({"weight":s.weight,"radiusMeters":s.radius,"tintLinear":s.tint});
        }
        let i = self.materials.len();
        self.materials.push(value);
        self.material_ids.insert(key, i);
        Ok(i)
    }

    fn add(&mut self, name: &str, draw: &Draw) -> Result<(), String> {
        let mat = self.material(&draw.mat)?;
        self.node(name, draw, mat)
    }
    fn node(&mut self, name: &str, draw: &Draw, mat: usize) -> Result<(), String> {
        let matrix = node_matrix(draw.matrix)?;
        let key = (Arc::as_ptr(&draw.mesh), mat);
        let mesh = if let Some(&i) = self.mesh_ids.get(&key) {
            i
        } else {
            let i = self.meshes.len();
            let geometry = match self.geometry.entry(key.0) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(self.buffer.geometry(&draw.mesh)?)
                }
            };
            // The shared buffer may already have tangents for a different
            // material. Advertise them only on primitives that require them.
            let mut attributes = *geometry;
            attributes.tangent = if draw.mat.needs_tangents() {
                let index = if let Some(index) = geometry.tangent {
                    index
                } else {
                    let values = crate::atlas::tangents(&draw.mesh)?;
                    let index = self.buffer.floats(
                        values.into_iter().map(|[x, y, z, sign]| [x, z, -y, sign]),
                        false,
                    )?;
                    geometry.tangent = Some(index);
                    index
                };
                Some(index)
            } else {
                None
            };
            self.meshes.push(MeshRecord {
                name: name.to_owned(),
                geometry: attributes,
                material: mat,
            });
            self.mesh_ids.insert(key, i);
            i
        };
        self.nodes.push(Node {
            name: name.to_owned(),
            mesh,
            matrix: (draw.matrix != Mat4::IDENTITY).then_some(matrix),
        });
        Ok(())
    }

    fn finish(self) -> Result<Vec<u8>, String> {
        let mut json =
            Vec::with_capacity(512 + self.nodes.len() * 192 + self.buffer.accessors.len() * 192);
        serde_json::to_writer(&mut json, &self).map_err(|e| e.to_string())?;
        pack_glb(json, self.buffer.bytes)
    }
}

pub(crate) fn pack_glb(mut json: Vec<u8>, mut out: Vec<u8>) -> Result<Vec<u8>, String> {
    json.resize(json.len().next_multiple_of(4), b' ');
    out.resize(out.len().next_multiple_of(4), 0);
    let bin_len = out.len();
    let total = u32::try_from(28u64 + json.len() as u64 + bin_len as u64)
        .map_err(|_| "GLB exceeds 4 GiB limit")?;
    out.try_reserve_exact(28 + json.len())
        .map_err(|_| "insufficient memory for GLB")?;
    out.resize(total as usize, 0);
    let end = 20 + json.len();
    out.copy_within(0..bin_len, end + 8);
    out[..4].copy_from_slice(b"glTF");
    out[4..8].copy_from_slice(&2_u32.to_le_bytes());
    out[8..12].copy_from_slice(&total.to_le_bytes());
    out[12..16].copy_from_slice(&(json.len() as u32).to_le_bytes());
    out[16..20].copy_from_slice(b"JSON");
    out[20..end].copy_from_slice(&json);
    out[end..end + 4].copy_from_slice(&(bin_len as u32).to_le_bytes());
    out[end + 4..end + 8].copy_from_slice(b"BIN\0");
    Ok(out)
}

thread_local! {
    static LIGHT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// Write files for people with many large pictures as JPEG. A set of painted
/// maps takes a tenth of the room and nobody sees the difference.
pub(crate) fn light<T>(on: bool, work: impl FnOnce() -> T) -> T {
    let before = LIGHT.replace(on);
    let out = work();
    LIGHT.set(before);
    out
}
/// Whether the pictures of these parts would make a heavy file.
pub(crate) fn heavy(items: &[(String, Draw)]) -> bool {
    let mut seen = std::collections::HashSet::new();
    let maps = items.iter().flat_map(|(_, d)| {
        let m = &d.mat.maps;
        [
            d.mat.texture.as_ref(),
            m.normal.as_ref(),
            m.roughness.as_ref(),
        ]
    });
    let new = maps.flatten().filter(|t| seen.insert(Arc::as_ptr(t)));
    let pixels: u64 = new.map(|t| u64::from(t.width) * u64::from(t.height)).sum();
    pixels > 12 << 20
}

pub fn glb(items: &[(String, Draw)]) -> Result<Vec<u8>, String> {
    with_panels(items, &[])
}

pub(crate) fn with_panels(items: &[(String, Draw)], panels: &[Panel]) -> Result<Vec<u8>, String> {
    if items.is_empty() {
        return Err("no geometry to export".into());
    }
    let mut out = Export {
        nodes: Vec::with_capacity(items.len() + panels.len()),
        sidecars: items
            .iter()
            .any(|(_, d)| d.mat.maps.active())
            .then(HashMap::new),
        ..Export::default()
    };
    out.buffer.light = LIGHT.get();
    for (name, draw) in items {
        out.add(name, draw).map_err(|e| format!("{name}: {e}"))?;
    }
    out.panels(panels)?;
    out.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<(String, Draw)> {
        let mesh = Arc::new(Mesh {
            positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            normals: vec![[0., 0., 1.]; 3],
            uvs: vec![[0.125, 0.25], [0.875, 0.25], [0.125, 0.75]],
            indices: vec![0, 1, 2],
        });
        let texture = Arc::new(Texture {
            width: 2,
            height: 2,
            rgb: vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255],
        });
        let item = |name: &str, matrix: Mat4, roughness: f32| {
            (
                name.to_string(),
                Draw {
                    mesh: mesh.clone(),
                    matrix,
                    mat: Material {
                        name: None,
                        finish: None,
                        color: [0.5, 0.75, 1.],
                        metallic: 0.25,
                        roughness,
                        texture: Some(texture.clone()),
                        maps: Default::default(),
                        subsurface: Default::default(),
                    },
                },
            )
        };
        vec![
            item("Panel", Mat4::IDENTITY, 0.5),
            item(
                "Mirror",
                Mat4::from_scale_rotation_translation(
                    Vec3::new(-2., 3., 4.),
                    glam::Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                    Vec3::new(2., 4., 8.),
                ),
                0.5,
            ),
            item(
                "Gloss",
                Mat4::from_translation(Vec3::new(0., 2., 4.)),
                0.125,
            ),
        ]
    }

    #[test]
    fn round_trip_fixture() {
        let bytes = glb(&fixture()).unwrap();
        assert_eq!(bytes, glb(&fixture()).unwrap());
        let word = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!(&bytes[..4], b"glTF");
        assert_eq!(word(4), 2);
        assert_eq!(word(8), bytes.len());
        assert_eq!(&bytes[16..20], b"JSON");
        let end = 20 + word(12);
        assert_eq!(&bytes[end + 4..end + 8], b"BIN\0");
        assert_eq!(end + 8 + word(end), bytes.len());
        let doc: Value = serde_json::from_slice(&bytes[20..end]).unwrap();
        for (key, count) in [
            ("nodes", 3),
            ("meshes", 2),
            ("materials", 2),
            ("textures", 1),
            ("accessors", 4),
            ("bufferViews", 5),
        ] {
            assert_eq!(doc[key].as_array().unwrap().len(), count);
        }
        for view in doc["bufferViews"].as_array().unwrap() {
            let start = view["byteOffset"].as_u64().unwrap();
            assert_eq!(start % 4, 0);
            assert!(start + view["byteLength"].as_u64().unwrap() <= word(end) as u64);
        }
        // Existing GLB readers and the delivery profiles rely on the same
        // sorted JSON and number precision before and after direct encoding.
        let mut export = Export::default();
        for (id, draw) in &fixture() {
            export.add(id, draw).unwrap();
        }
        let canonical = serde_json::to_vec(&serde_json::to_value(&export).unwrap()).unwrap();
        assert_eq!(&bytes[20..20 + canonical.len()], canonical.as_slice());
        assert!(bytes[20 + canonical.len()..end].iter().all(|&b| b == b' '));
        assert_eq!(doc["nodes"][0]["mesh"], doc["nodes"][1]["mesh"]);
        assert_eq!(doc["accessors"][0]["min"], json!([0., 0., -1.]));
        assert_eq!(doc["accessors"][0]["max"], json!([1., 0., 0.]));
        assert_eq!(
            doc["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"],
            json!([0.5, 0.75, 1., 1.])
        );
        if let Some(path) = std::env::var_os("JOLTCAD_TEST_GLB") {
            std::fs::write(path, bytes).unwrap();
        }
    }

    #[test]
    fn index_width_avoids_primitive_restart() {
        let mut mesh = Mesh {
            positions: vec![[1., 2., 3.]; 65536],
            normals: vec![[0., 1., 0.]; 65536],
            uvs: vec![[0., 1.]; 65536],
            indices: vec![0, 1, 65535],
        };
        let mut buffer = Buffer::default();
        buffer.geometry(&mesh).unwrap();
        assert_eq!(buffer.accessors[3].component, UNSIGNED_INT);
        mesh.positions.pop();
        mesh.normals.pop();
        mesh.uvs.pop();
        mesh.indices[2] = 65534;
        buffer.geometry(&mesh).unwrap();
        assert_eq!(buffer.accessors[7].component, UNSIGNED_SHORT);
    }

    #[test]
    fn bulk_attributes_keep_finite_checks_and_index_width() {
        let scene = fixture();
        for field in 0..5 {
            let mut damaged = scene.clone();
            let m = Arc::make_mut(&mut damaged[0].1.mesh);
            match field {
                0 => m.positions[2][1] = f32::INFINITY,
                1 => m.normals[2] = [0.; 3],
                2 => m.uvs[2][0] = f32::NAN,
                3 => m.indices[2] = 65536,
                _ => m.indices.clear(),
            }
            assert!(glb(&damaged).is_err(), "attribute {field}");
        }
        let mut buffer = Buffer::default();
        let index = buffer
            .floats([[0., -0., 3., -1.]].into_iter(), false)
            .unwrap();
        assert_eq!(buffer.accessors[index].count, 1);
        assert_eq!(
            buffer.bytes,
            [0f32, -0., 3., -1.].map(f32::to_le_bytes).concat()
        );
        assert!(
            buffer
                .floats([[0., 0., 0., f32::NAN]].into_iter(), false)
                .is_err()
        );
    }

    #[test]
    fn rejects_invalid_data() {
        assert!(glb(&[]).is_err());
        let mut scene = fixture();
        scene[0].1.matrix = Mat4::ZERO;
        assert!(glb(&scene).is_err());
        scene[0].1.matrix = Mat4::IDENTITY;
        scene[0].1.matrix.y_axis.x = 0.35;
        assert!(glb(&scene).is_err());
        scene[0].1.matrix = Mat4::IDENTITY;
        scene[0].1.mat.metallic = f32::NAN;
        assert!(glb(&scene).is_err());
        let mut scene = fixture();
        scene[0].1.mesh = Arc::new(Mesh {
            indices: vec![0, 1, 3],
            ..(*scene[0].1.mesh).clone()
        });
        assert!(glb(&scene).is_err());
    }
}
