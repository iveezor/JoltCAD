//! Self-contained glTF 2.0. Draws can share their geometry even when their materials differ.
mod panels;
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

// A -90 degree rotation about X. Conjugate node transforms by this same
// matrix so the imported local axes and object origins are preserved too.
fn y_up([x, y, z]: [f32; 3]) -> [f32; 3] {
    [x, z, -y]
}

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

#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Buffer {
    fn view(&mut self, start: usize, target: Option<u32>) -> usize {
        let index = self.views.len();
        let mut value = json!({"buffer":0,"byteOffset":start,"byteLength":self.bytes.len()-start});
        if let Some(t) = target {
            value["target"] = json!(t);
        }
        self.views.push(value);
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        index
    }

    fn floats<const N: usize>(
        &mut self,
        values: impl Iterator<Item = [f32; N]>,
        bounds: bool,
    ) -> Result<usize, String> {
        let start = self.bytes.len();
        let (mut min, mut max) = ([f32::INFINITY; N], [f32::NEG_INFINITY; N]);
        for row in values {
            for (i, v) in row.into_iter().enumerate() {
                if !v.is_finite() {
                    return Err("non-finite mesh attribute".into());
                }
                if bounds {
                    min[i] = min[i].min(v);
                    max[i] = max[i].max(v);
                }
                self.bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        let count = (self.bytes.len() - start) / (4 * N);
        let view = self.view(start, Some(ARRAY_BUFFER));
        let index = self.accessors.len();
        let mut accessor =
            json!({"bufferView":view,"componentType":FLOAT,"count":count,"type":format!("VEC{N}")});
        if bounds {
            accessor["min"] = json!(min.as_slice());
            accessor["max"] = json!(max.as_slice());
        }
        self.accessors.push(accessor);
        Ok(index)
    }

    fn geometry(&mut self, mesh: &Mesh) -> Result<Value, String> {
        let n = mesh.positions.len();
        if n == 0
            || mesh.normals.len() != n
            || mesh.uvs.len() != n
            || mesh.indices.is_empty()
            || !mesh.indices.len().is_multiple_of(3)
            || mesh
                .indices
                .iter()
                .any(|&i| i as usize >= n || i == u32::MAX)
        {
            return Err("invalid triangle mesh or attribute lengths".into());
        }
        let pos = self.floats(mesh.positions.iter().copied().map(y_up), true)?;
        let norm = self.floats(
            mesh.normals.iter().map(|v| {
                y_up(
                    Vec3::from(*v)
                        .try_normalize()
                        .unwrap_or(Vec3::NAN)
                        .to_array(),
                )
            }),
            false,
        )?;
        let uv = self.floats(mesh.uvs.iter().copied(), false)?;
        let start = self.bytes.len();
        // glTF reserves the all-ones index at every bit width.
        let component_type = if n <= u16::MAX as usize {
            for &i in &mesh.indices {
                self.bytes.extend_from_slice(&(i as u16).to_le_bytes());
            }
            UNSIGNED_SHORT
        } else {
            for i in &mesh.indices {
                self.bytes.extend_from_slice(&i.to_le_bytes());
            }
            UNSIGNED_INT
        };
        let view = self.view(start, Some(ELEMENT_ARRAY_BUFFER));
        let indices = self.accessors.len();
        self.accessors.push(json!({"bufferView":view,"componentType":component_type,"count":mesh.indices.len(),"type":"SCALAR"}));
        Ok(json!({"attributes":{"POSITION":pos,"NORMAL":norm,"TEXCOORD_0":uv},"indices":indices}))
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
type MaterialKey = ([u32; 5], [ImageKey; 4], [u32; 5]);
#[derive(Default)]
struct Export {
    buffer: Buffer,
    geometry: HashMap<*const Mesh, Value>,
    material_ids: HashMap<MaterialKey, usize>,
    packed_ids: HashMap<[ImageKey; 2], usize>,
    sidecars: Option<HashMap<*const Texture, usize>>,
    image_ids: HashMap<*const Texture, usize>,
    mesh_ids: HashMap<(*const Mesh, usize), usize>,
    nodes: Vec<Value>,
    meshes: Vec<Value>,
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
    fn packed(&mut self, maps: &SurfaceMaps) -> Result<usize, String> {
        let [rough, metal, _] = maps.keys();
        let key = [rough, metal];
        if let Some(&i) = self.packed_ids.get(&key) {
            return Ok(i);
        }
        let src = maps
            .roughness
            .as_ref()
            .or(maps.metallic.as_ref())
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
        if let Some(t) = &material.texture {
            pbr["baseColorTexture"] = json!({"index":self.image_id(t)?});
        }
        if maps.roughness.is_some() || maps.metallic.is_some() {
            pbr["metallicRoughnessTexture"] = json!({"index":self.packed(maps)?});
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
            let primitive = match self.geometry.entry(key.0) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(self.buffer.geometry(&draw.mesh)?)
                }
            };
            let mut primitive = primitive.clone();
            primitive["material"] = json!(mat);
            self.meshes
                .push(json!({"name":name,"primitives":[primitive]}));
            self.mesh_ids.insert(key, i);
            i
        };
        let mut node = json!({"name":name,"mesh":mesh});
        if draw.matrix != Mat4::IDENTITY {
            node["matrix"] = json!(matrix);
        }
        self.nodes.push(node);
        Ok(())
    }

    fn finish(self) -> Result<Vec<u8>, String> {
        let mut root = json!({"asset":{"version":"2.0","generator":"JoltCAD"},"scene":0,
            "scenes":[{"nodes":(0..self.nodes.len()).collect::<Vec<_>>()}],
            "buffers":[{"byteLength":self.buffer.bytes.len()}]});
        root["nodes"] = Value::Array(self.nodes);
        root["meshes"] = Value::Array(self.meshes);
        root["materials"] = Value::Array(self.materials);
        if let Some(files) = self.sidecars {
            root["extras"] = json!({"joltTextureCount":files.len()});
        }
        root["bufferViews"] = Value::Array(self.buffer.views);
        root["accessors"] = Value::Array(self.buffer.accessors);
        if !self.images.is_empty() {
            if self.panel_start.is_some() {
                root["extensionsUsed"] = json!(["KHR_materials_unlit"]);
                root["samplers"] = json!([{"wrapS":33071,"wrapT":33071}]);
            }
            root["textures"] = Value::Array(
                (0..self.images.len())
                    .map(|i| {
                        if self.panel_start.is_some_and(|start| i >= start) {
                            json!({"source":i,"sampler":0})
                        } else {
                            json!({"source":i})
                        }
                    })
                    .collect(),
            );
            root["images"] = Value::Array(self.images);
        }
        let mut json = serde_json::to_vec(&root).map_err(|e| e.to_string())?;
        json.resize(json.len().next_multiple_of(4), b' ');
        // Reuse the binary buffer for the final container. Large scenes often
        // have enough spare capacity for the much smaller JSON header.
        let mut out = self.buffer.bytes;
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
}

pub fn glb(items: &[(String, Draw)]) -> Result<Vec<u8>, String> {
    with_panels(items, &[])
}

pub(crate) fn with_panels(items: &[(String, Draw)], panels: &[Panel]) -> Result<Vec<u8>, String> {
    if items.is_empty() {
        return Err("no geometry to export".into());
    }
    let mut out = Export {
        sidecars: items
            .iter()
            .any(|(_, d)| d.mat.maps.active())
            .then(HashMap::new),
        ..Export::default()
    };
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
        assert_eq!(buffer.accessors[3]["componentType"], UNSIGNED_INT);
        mesh.positions.pop();
        mesh.normals.pop();
        mesh.uvs.pop();
        mesh.indices[2] = 65534;
        buffer.geometry(&mesh).unwrap();
        assert_eq!(buffer.accessors[7]["componentType"], UNSIGNED_SHORT);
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
