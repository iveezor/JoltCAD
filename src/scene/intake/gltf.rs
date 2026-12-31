//! Binary glTF. Reads the mesh, its materials and pictures. Skins, clips and
//! extensions that change geometry are reported or refused, never guessed.
use super::{Model, Part, Res, Skin, Surface};
use glam::{Mat4, Quat, Vec3, Vec4};
use serde_json::Value;

pub(super) fn read(bytes: &[u8]) -> Res<Model> {
    let word = |i: usize| -> Res<usize> {
        bytes
            .get(i..i + 4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize)
            .ok_or_else(|| "short GLB file".into())
    };
    if word(4)? != 2 {
        return Err("only glTF 2 GLB files are read".into());
    }
    let (mut at, mut json, mut bin) = (12, None, &bytes[..0]);
    while at + 8 <= bytes.len() {
        let len = word(at)?;
        let kind = word(at + 4)?;
        let data = bytes.get(at + 8..at + 8 + len).ok_or("short GLB chunk")?;
        match kind {
            0x4E4F_534A => json = Some(data),
            0x004E_4942 => bin = data,
            _ => (),
        }
        at += 8 + len.next_multiple_of(4);
    }
    let doc: Value = serde_json::from_slice(json.ok_or("GLB without a scene")?)
        .map_err(|e| format!("GLB scene: {e}"))?;
    File { doc: &doc, bin }.model()
}

struct File<'a> {
    doc: &'a Value,
    bin: &'a [u8],
}
fn int(v: &Value, key: &str) -> Option<usize> {
    v[key].as_u64().map(|n| n as usize)
}
fn floats<const N: usize>(v: &Value, default: [f32; N]) -> [f32; N] {
    let mut out = default;
    if let Some(a) = v.as_array() {
        for (o, x) in out.iter_mut().zip(a) {
            *o = x.as_f64().unwrap_or(*o as f64) as f32;
        }
    }
    out
}
impl<'a> File<'a> {
    fn view(&self, i: usize) -> Res<(&'a [u8], usize)> {
        let v = &self.doc["bufferViews"][i];
        if v["extensions"]["EXT_meshopt_compression"].is_object() {
            return Err("meshopt-compressed GLB, export it without compression".into());
        }
        let start = int(v, "byteOffset").unwrap_or(0);
        let len = int(v, "byteLength").ok_or("GLB view without a length")?;
        Ok((
            start
                .checked_add(len)
                .and_then(|end| self.bin.get(start..end))
                .ok_or("GLB view outside its data")?,
            int(v, "byteStride").unwrap_or(0),
        ))
    }
    /// Rows of an accessor as floats, normalized where the file says so.
    fn rows(&self, index: usize) -> Res<Vec<[f32; 4]>> {
        let a = &self.doc["accessors"][index];
        let count = int(a, "count").ok_or("bad GLB accessor")?;
        if count > 12_000_000 {
            return Err("GLB accessor too large".into());
        }
        let width = match a["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            _ => return Err("unexpected GLB accessor type".into()),
        };
        let kind = int(a, "componentType").unwrap_or(0);
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err("unknown GLB component".into()),
        };
        let normalized = a["normalized"].as_bool().unwrap_or(false);
        let mut out = vec![[0f32; 4]; count];
        let Some(view) = int(a, "bufferView") else {
            return Ok(out);
        };
        let (data, stride) = self.view(view)?;
        let stride = if stride == 0 { width * size } else { stride };
        let base = int(a, "byteOffset").unwrap_or(0);
        if count > 0 && base + (count - 1) * stride + width * size > data.len() {
            return Err("GLB accessor outside its view".into());
        }
        for (i, row) in out.iter_mut().enumerate() {
            for (c, value) in row.iter_mut().enumerate().take(width) {
                let p = base + i * stride + c * size;
                let b = &data[p..p + size];
                let (v, top) = match kind {
                    5120 => (b[0] as i8 as f32, 127.),
                    5121 => (b[0] as f32, 255.),
                    5122 => (i16::from_le_bytes([b[0], b[1]]) as f32, 32767.),
                    5123 => (u16::from_le_bytes([b[0], b[1]]) as f32, 65535.),
                    5125 => (u32::from_le_bytes(b.try_into().unwrap()) as f32, 1.),
                    _ => (f32::from_le_bytes(b.try_into().unwrap()), 1.),
                };
                *value = if normalized { (v / top).max(-1.) } else { v };
            }
        }
        Ok(out)
    }
    fn indices(&self, index: usize) -> Res<Vec<u32>> {
        let a = &self.doc["accessors"][index];
        // Large meshes pass 2^24 vertices nowhere near the limits here, so
        // the shared float path stays exact.
        if int(a, "count").is_some_and(|n| n > 12_000_000) {
            return Err("GLB index list too large".into());
        }
        Ok(self.rows(index)?.iter().map(|r| r[0] as u32).collect())
    }
    fn picture(&self, texture: &Value) -> Res<Option<usize>> {
        let Some(t) = int(texture, "index") else {
            return Ok(None);
        };
        if int(texture, "texCoord").unwrap_or(0) != 0 {
            return Ok(None);
        }
        Ok(int(&self.doc["textures"][t], "source"))
    }
    fn image(&self, i: usize) -> Res<Vec<u8>> {
        let v = &self.doc["images"][i];
        let view = int(v, "bufferView")
            .ok_or("GLB pictures must be inside the file, export as one GLB")?;
        Ok(self.view(view)?.0.to_vec())
    }
    fn local(node: &Value) -> Mat4 {
        if node["matrix"].is_array() {
            return Mat4::from_cols_array(&floats(&node["matrix"], Mat4::IDENTITY.to_cols_array()));
        }
        Mat4::from_scale_rotation_translation(
            floats(&node["scale"], [1.; 3]).into(),
            Quat::from_array(floats(&node["rotation"], [0., 0., 0., 1.])).normalize(),
            floats(&node["translation"], [0.; 3]).into(),
        )
    }
    fn model(&self) -> Res<Model> {
        let doc = self.doc;
        for e in doc["extensionsRequired"].as_array().into_iter().flatten() {
            let name = e.as_str().unwrap_or("");
            if !matches!(name, "KHR_mesh_quantization" | "KHR_texture_transform")
                && !name.starts_with("KHR_materials_")
            {
                return Err(format!("GLB needs {name}, export it without compression"));
            }
        }
        let mut out = Model::default();
        let mut used = std::collections::BTreeMap::new();
        let mut picture = |out: &mut Model, slot: Option<usize>| -> Res<Option<usize>> {
            let Some(i) = slot else { return Ok(None) };
            if let Some(&k) = used.get(&i) {
                return Ok(Some(k));
            }
            out.pictures.push(self.image(i)?);
            used.insert(i, out.pictures.len() - 1);
            Ok(Some(out.pictures.len() - 1))
        };
        for m in doc["materials"].as_array().into_iter().flatten() {
            let pbr = &m["pbrMetallicRoughness"];
            let [r, g, b, a] = floats(&pbr["baseColorFactor"], [1.; 4]);
            let mr = picture(&mut out, self.picture(&pbr["metallicRoughnessTexture"])?)?;
            let albedo = picture(&mut out, self.picture(&pbr["baseColorTexture"])?)?;
            let surface = Surface {
                name: m["name"].as_str().unwrap_or("").into(),
                color: [r, g, b],
                opacity: if m["alphaMode"] == "BLEND" { a } else { 1. },
                cut: match m["alphaMode"].as_str() {
                    Some("MASK") => {
                        let edge = m["alphaCutoff"].as_f64().unwrap_or(0.5) as f32;
                        Some((edge / a.max(1e-3)).clamp(1e-3, 1.))
                    }
                    Some("BLEND") => Some(0.),
                    _ => None,
                }
                .and_then(|edge| Some((albedo?, edge))),
                metal: pbr["metallicFactor"].as_f64().unwrap_or(1.) as f32,
                rough: pbr["roughnessFactor"].as_f64().unwrap_or(1.) as f32,
                albedo,
                metal_map: mr.map(|k| (k, 2)),
                rough_map: mr.map(|k| (k, 1)),
                normal: picture(&mut out, self.picture(&m["normalTexture"])?)?,
                glow: floats(&m["emissiveFactor"], [0.; 3]),
                glow_map: picture(&mut out, self.picture(&m["emissiveTexture"])?)?,
            };
            out.surfaces.push(surface);
        }
        let nodes = doc["nodes"].as_array().map_or(0, Vec::len);
        let roots: Vec<usize> = doc["scenes"][int(doc, "scene").unwrap_or(0)]["nodes"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_u64().map(|n| n as usize))
                    .collect()
            })
            .unwrap_or_else(|| (0..nodes).collect());
        let mut world = vec![None; nodes];
        let mut parent = vec![None; nodes];
        let mut stack: Vec<_> = roots.iter().map(|&n| (n, None, Mat4::IDENTITY)).collect();
        while let Some((n, up, base)) = stack.pop() {
            if n >= nodes || world[n].is_some() {
                continue;
            }
            let node = &doc["nodes"][n];
            let m = base * Self::local(node);
            world[n] = Some(m);
            parent[n] = up;
            for c in node["children"].as_array().into_iter().flatten() {
                if let Some(c) = c.as_u64() {
                    stack.push((c as usize, Some(n), m));
                }
            }
        }
        for n in 0..nodes {
            let node = &doc["nodes"][n];
            let (Some(matrix), Some(mesh)) = (world[n], int(node, "mesh")) else {
                continue;
            };
            let label = node["name"]
                .as_str()
                .or(doc["meshes"][mesh]["name"].as_str())
                .unwrap_or("");
            // A skinned mesh stands where its joints put it, not its node.
            let skin = int(node, "skin")
                .map(|s| self.skin(s, &world))
                .transpose()?;
            for p in doc["meshes"][mesh]["primitives"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if p["extensions"]["KHR_draco_mesh_compression"].is_object() {
                    return Err("Draco-compressed GLB, export it without compression".into());
                }
                if int(p, "mode").unwrap_or(4) != 4 {
                    continue;
                }
                let at = &p["attributes"];
                let rows = |key: &str| int(at, key).map(|i| self.rows(i)).transpose();
                let points = rows("POSITION")?.ok_or("GLB mesh without positions")?;
                let n = points.len();
                let fits = |v: Option<Vec<[f32; 4]>>| v.filter(|v| v.len() == n);
                let mut positions: Vec<Vec3> =
                    points.iter().map(|r| Vec3::new(r[0], r[1], r[2])).collect();
                let mut normals: Option<Vec<Vec3>> = fits(rows("NORMAL")?)
                    .map(|v| v.iter().map(|r| Vec3::new(r[0], r[1], r[2])).collect());
                if let (Some(joints), Some(j), Some(w)) =
                    (&skin, fits(rows("JOINTS_0")?), fits(rows("WEIGHTS_0")?))
                {
                    for i in 0..n {
                        let total: f32 = w[i].iter().sum();
                        if total <= 0. {
                            continue;
                        }
                        let m = (0..4).fold(Mat4::ZERO, |sum, k| {
                            sum + joints
                                .get(j[i][k] as usize)
                                .copied()
                                .unwrap_or(Mat4::IDENTITY)
                                * (w[i][k] / total)
                        });
                        positions[i] = m.transform_point3(positions[i]);
                        if let Some(v) = &mut normals {
                            v[i] = m.transform_vector3(v[i]);
                        }
                    }
                    out.skin = Skin::Posed;
                } else {
                    let turn = glam::Mat3::from_mat4(matrix).inverse().transpose();
                    for p in &mut positions {
                        *p = matrix.transform_point3(*p);
                    }
                    for v in normals.iter_mut().flatten() {
                        *v = turn * *v;
                    }
                }
                let mut indices = match int(p, "indices") {
                    Some(i) => self.indices(i)?,
                    None => (0..n as u32).collect(),
                };
                if skin.is_none() && matrix.determinant() < 0. {
                    for t in indices.as_chunks_mut::<3>().0 {
                        t.swap(1, 2);
                    }
                }
                out.parts.push(Part {
                    name: label.into(),
                    positions,
                    normals,
                    uvs: fits(rows("TEXCOORD_0")?)
                        .map(|v| v.iter().map(|r| [r[0], r[1]]).collect()),
                    indices,
                    surface: int(p, "material"),
                });
            }
        }
        out.clips = doc["animations"].as_array().map_or(0, Vec::len);
        Ok(out)
    }
    fn skin(&self, index: usize, world: &[Option<Mat4>]) -> Res<Vec<Mat4>> {
        let s = &self.doc["skins"][index];
        let joints = s["joints"].as_array().ok_or("GLB skin without joints")?;
        let bind = int(s, "inverseBindMatrices")
            .map(|i| self.matrices(i))
            .transpose()?;
        Ok(joints
            .iter()
            .enumerate()
            .map(|(k, j)| {
                let w = j
                    .as_u64()
                    .and_then(|n| world.get(n as usize).copied().flatten())
                    .unwrap_or(Mat4::IDENTITY);
                w * bind
                    .as_ref()
                    .and_then(|b| b.get(k).copied())
                    .unwrap_or(Mat4::IDENTITY)
            })
            .collect())
    }
    fn matrices(&self, index: usize) -> Res<Vec<Mat4>> {
        let a = &self.doc["accessors"][index];
        let (data, _) = self.view(int(a, "bufferView").ok_or("bad GLB matrices")?)?;
        let base = int(a, "byteOffset").unwrap_or(0);
        let count = int(a, "count").unwrap_or(0);
        let raw = data
            .get(base..base + count * 64)
            .ok_or("short GLB matrices")?;
        Ok(raw
            .as_chunks::<64>()
            .0
            .iter()
            .map(|m| {
                let v: Vec<f32> = m
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| f32::from_le_bytes(*b))
                    .collect();
                Mat4::from_cols(
                    Vec4::from_slice(&v[0..4]),
                    Vec4::from_slice(&v[4..8]),
                    Vec4::from_slice(&v[8..12]),
                    Vec4::from_slice(&v[12..16]),
                )
            })
            .collect())
    }
}
