//! Binary FBX 7.4, made from a finished GLB so both formats always hold the
//! same shapes, skins and motion. Lengths are written in centimeters, the unit
//! every importer assumes.
use crate::media;
use glam::{DMat4, DQuat, DVec3, EulerRot};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet, hash_map::Entry};

type Res<T> = Result<T, String>;
const CM: f64 = 100.;
/// FBX time units per second.
const TICKS: f64 = 46_186_158_000.;
const RATE: f64 = 30.;

enum P {
    Flag(bool),
    Int(i32),
    Long(i64),
    Real(f64),
    Text(String),
    Raw(Vec<u8>),
    Ints(Vec<i32>),
    Longs(Vec<i64>),
    Floats(Vec<f32>),
    Reals(Vec<f64>),
}
impl From<i32> for P {
    fn from(v: i32) -> Self {
        Self::Int(v)
    }
}
impl From<i64> for P {
    fn from(v: i64) -> Self {
        Self::Long(v)
    }
}
impl From<f64> for P {
    fn from(v: f64) -> Self {
        Self::Real(v)
    }
}
impl From<&str> for P {
    fn from(v: &str) -> Self {
        Self::Text(v.into())
    }
}
impl From<String> for P {
    fn from(v: String) -> Self {
        Self::Text(v)
    }
}
struct N {
    name: &'static str,
    values: Vec<P>,
    inside: Vec<N>,
}
fn n(name: &'static str, values: Vec<P>) -> N {
    N {
        name,
        values,
        inside: vec![],
    }
}
/// A node with one value.
fn one(name: &'static str, v: impl Into<P>) -> N {
    n(name, vec![v.into()])
}
/// A setting: its name, two type words, flags and values.
fn set(key: &str, kind: &str, label: &str, flags: &str, values: Vec<P>) -> N {
    let mut v: Vec<P> = [key, kind, label, flags].map(P::from).into();
    v.extend(values);
    n("P", v)
}
fn int(key: &str, v: i32) -> N {
    set(key, "int", "Integer", "", vec![v.into()])
}
fn real(key: &str, v: f64) -> N {
    set(key, "Number", "", "A", vec![v.into()])
}
fn double(key: &str, v: f64) -> N {
    set(key, "double", "Number", "", vec![v.into()])
}
fn time(key: &str, v: i64) -> N {
    set(key, "KTime", "Time", "", vec![v.into()])
}
fn color(key: &str, v: [f64; 3]) -> N {
    set(key, "Color", "", "A", v.map(P::from).into())
}
fn triple(key: &str, v: DVec3) -> N {
    set(key, key, "", "A", v.to_array().map(P::from).into())
}
impl N {
    fn with(mut self, inside: Vec<N>) -> Self {
        self.inside.extend(inside);
        self
    }
    fn write(&self, out: &mut Vec<u8>) -> Res<()> {
        let head = out.len();
        out.extend([0; 12]);
        out.push(self.name.len() as u8);
        out.extend(self.name.as_bytes());
        let start = out.len();
        for v in &self.values {
            v.write(out)?;
        }
        let size = out.len() - start;
        for c in &self.inside {
            c.write(out)?;
        }
        if !self.inside.is_empty() || self.values.is_empty() {
            out.extend([0; 13]);
        }
        for (i, v) in [out.len(), self.values.len(), size].into_iter().enumerate() {
            let v = u32::try_from(v).map_err(|_| "FBX larger than 4 GiB")?;
            out[head + i * 4..head + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        Ok(())
    }
}
impl P {
    fn write(&self, out: &mut Vec<u8>) -> Res<()> {
        fn array<const K: usize>(
            out: &mut Vec<u8>,
            code: u8,
            count: usize,
            bytes: impl Iterator<Item = [u8; K]>,
        ) -> Res<()> {
            let raw: Vec<u8> = bytes.flatten().collect();
            // Short lists are not worth packing.
            let packed =
                (raw.len() > 128).then(|| miniz_oxide::deflate::compress_to_vec_zlib(&raw, 1));
            let data = packed.as_ref().unwrap_or(&raw);
            out.push(code);
            for v in [count, usize::from(packed.is_some()), data.len()] {
                let v = u32::try_from(v).map_err(|_| "FBX list too long")?;
                out.extend(v.to_le_bytes());
            }
            out.extend(data);
            Ok(())
        }
        match self {
            Self::Flag(v) => out.extend([b'C', u8::from(*v)]),
            Self::Int(v) => {
                out.push(b'I');
                out.extend(v.to_le_bytes());
            }
            Self::Long(v) => {
                out.push(b'L');
                out.extend(v.to_le_bytes());
            }
            Self::Real(v) => {
                out.push(b'D');
                out.extend(v.to_le_bytes());
            }
            Self::Text(v) => {
                out.push(b'S');
                out.extend((v.len() as u32).to_le_bytes());
                out.extend(v.as_bytes());
            }
            Self::Raw(v) => {
                out.push(b'R');
                out.extend((v.len() as u32).to_le_bytes());
                out.extend(v);
            }
            Self::Ints(v) => array(out, b'i', v.len(), v.iter().map(|v| v.to_le_bytes()))?,
            Self::Longs(v) => array(out, b'l', v.len(), v.iter().map(|v| v.to_le_bytes()))?,
            Self::Floats(v) => array(out, b'f', v.len(), v.iter().map(|v| v.to_le_bytes()))?,
            Self::Reals(v) => array(out, b'd', v.len(), v.iter().map(|v| v.to_le_bytes()))?,
        }
        Ok(())
    }
}

/// The GLB being converted.
struct Source<'a> {
    root: Value,
    bin: &'a [u8],
}
fn list<'v>(v: &'v Value, key: &str) -> &'v [Value] {
    v[key].as_array().map_or(&[], Vec::as_slice)
}
fn at(v: &Value) -> Option<usize> {
    v.as_u64().map(|v| v as usize)
}
fn numbers<const K: usize>(v: &Value, default: [f64; K]) -> [f64; K] {
    std::array::from_fn(|i| v[i].as_f64().unwrap_or(default[i]))
}
impl<'a> Source<'a> {
    fn open(glb: &'a [u8]) -> Res<Self> {
        let bad = || "damaged GLB".to_owned();
        let size = |i: usize| {
            let b = glb.get(i..i + 4)?;
            Some(u32::from_le_bytes(b.try_into().ok()?) as usize)
        };
        let text = size(12).ok_or_else(bad)?;
        let root = glb.get(20..20 + text).ok_or_else(bad)?;
        let root = serde_json::from_slice(root).map_err(|e| e.to_string())?;
        let bin = match size(20 + text) {
            Some(len) => glb.get(28 + text..28 + text + len).ok_or_else(bad)?,
            None => &[],
        };
        Ok(Self { root, bin })
    }
    fn view(&self, i: usize) -> Res<&'a [u8]> {
        let v = &self.root["bufferViews"][i];
        let from = at(&v["byteOffset"]).unwrap_or(0);
        let len = at(&v["byteLength"]).ok_or("GLB view without length")?;
        self.bin
            .get(from..from + len)
            .ok_or_else(|| "damaged GLB view".into())
    }
    /// Rows of an accessor, as this program writes them: tightly packed.
    fn rows<const K: usize>(&self, i: usize) -> Res<Vec<[f64; K]>> {
        let a = &self.root["accessors"][i];
        let bytes = self.view(at(&a["bufferView"]).ok_or("GLB accessor without data")?)?;
        let bytes = &bytes[at(&a["byteOffset"]).unwrap_or(0).min(bytes.len())..];
        let count = at(&a["count"]).unwrap_or(0);
        let kind = at(&a["componentType"]).unwrap_or(0);
        let wide = match kind {
            5121 => 1,
            5123 => 2,
            5125 | 5126 => 4,
            _ => return Err("unsupported GLB numbers".into()),
        };
        if bytes.len() < count * K * wide {
            return Err("GLB accessor too short".into());
        }
        let get = |b: &[u8]| match kind {
            5121 => f64::from(b[0]),
            5123 => f64::from(u16::from_le_bytes([b[0], b[1]])),
            5125 => f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            _ => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        };
        Ok(bytes
            .chunks_exact(K * wide)
            .take(count)
            .map(|row| std::array::from_fn(|k| get(&row[k * wide..])))
            .collect())
    }
    fn image(&self, texture: &Value) -> Option<usize> {
        at(&self.root["textures"][at(&texture["index"])?]["source"])
    }
    fn picture(&self, image: usize) -> Res<&'a [u8]> {
        self.view(at(&self.root["images"][image]["bufferView"]).ok_or("GLB picture is not inside")?)
    }
    /// One channel of a picture as a gray PNG.
    fn channel(&self, image: usize, k: usize) -> Res<Vec<u8>> {
        let (w, h, color, data) = media::decode_png(self.picture(image)?, 8192, 1 << 26)?;
        let step = color.samples();
        let gray: Vec<u8> = data
            .chunks_exact(step)
            .map(|p| p[k.min(step - 1)])
            .collect();
        media::encode_gray_png(w, h, &gray, false)
    }
}

/// Turns about X, then Y, then Z, in degrees.
fn degrees(q: DQuat) -> DVec3 {
    let (z, y, x) = q.normalize().to_euler(EulerRot::ZYX);
    DVec3::new(x, y, z) * 180. / std::f64::consts::PI
}
/// The same turn, written closest to the one before.
fn follow(now: DVec3, last: DVec3) -> DVec3 {
    let near = |v: DVec3| v - ((v - last) / 360.).round() * 360.;
    let a = near(now);
    let b = near(DVec3::new(now.x + 180., 180. - now.y, now.z + 180.));
    if a.distance_squared(last) <= b.distance_squared(last) {
        a
    } else {
        b
    }
}
struct Placed {
    at: DVec3,
    turn: DQuat,
    size: DVec3,
}
fn placed(node: &Value) -> Placed {
    if node["matrix"].is_array() {
        let m = DMat4::from_cols_array(&numbers(&node["matrix"], [0.; 16]));
        let (size, turn, at) = m.to_scale_rotation_translation();
        return Placed { at, turn, size };
    }
    Placed {
        at: numbers(&node["translation"], [0.; 3]).into(),
        turn: DQuat::from_array(numbers(&node["rotation"], [0., 0., 0., 1.])).normalize(),
        size: numbers(&node["scale"], [1.; 3]).into(),
    }
}
impl Placed {
    fn matrix(&self) -> DMat4 {
        DMat4::from_scale_rotation_translation(self.size, self.turn, self.at * CM)
    }
}

#[derive(Default)]
struct Out {
    objects: Vec<N>,
    links: Vec<N>,
    last: i64,
    /// Pictures lie next to the file instead of inside.
    pictures: Pictures,
}
impl Out {
    fn id(&mut self) -> i64 {
        self.last += 1;
        1_000_000 + self.last
    }
    /// An object with its identity, `name::Class` and kind.
    fn put(
        &mut self,
        node: &'static str,
        name: &str,
        class: &str,
        kind: &str,
        inside: Vec<N>,
    ) -> i64 {
        let id = self.id();
        let label = format!("{name}\0\x01{class}");
        self.objects
            .push(n(node, vec![id.into(), label.into(), kind.into()]).with(inside));
        id
    }
    fn link(&mut self, child: i64, parent: i64) {
        self.links
            .push(n("C", vec!["OO".into(), child.into(), parent.into()]));
    }
    fn feed(&mut self, child: i64, parent: i64, key: &str) {
        self.links.push(n(
            "C",
            vec!["OP".into(), child.into(), parent.into(), key.into()],
        ));
    }
    fn picture(&mut self, name: &str, png: Vec<u8>) -> i64 {
        let file = format!("{name}.png");
        let inside = if self.pictures == Pictures::Inside {
            vec![P::Raw(png)]
        } else {
            vec![]
        };
        let clip = self.put(
            "Video",
            name,
            "Video",
            "Clip",
            vec![
                one("Type", "Clip"),
                n("Properties70", vec![]).with(vec![set(
                    "Path",
                    "KString",
                    "XRefUrl",
                    "",
                    vec![file.as_str().into()],
                )]),
                one("UseMipMap", 0),
                one("Filename", file.as_str()),
                one("RelativeFilename", file.as_str()),
                n("Content", inside),
            ],
        );
        let id = self.put(
            "Texture",
            name,
            "Texture",
            "",
            vec![
                one("Type", "TextureVideoClip"),
                one("Version", 202),
                one("TextureName", format!("{name}\0\x01Texture")),
                n("Properties70", vec![]).with(vec![
                    set("UVSet", "KString", "", "", vec!["UVMap".into()]),
                    set("UseMaterial", "bool", "", "", vec![1.into()]),
                ]),
                one("Media", format!("{name}\0\x01Video")),
                one("FileName", file.as_str()),
                one("RelativeFilename", file.as_str()),
                n("ModelUVTranslation", vec![0f64.into(), 0f64.into()]),
                n("ModelUVScaling", vec![1f64.into(), 1f64.into()]),
                one("Texture_Alpha_Source", "None"),
                n("Cropping", vec![0.into(), 0.into(), 0.into(), 0.into()]),
            ],
        );
        self.link(clip, id);
        id
    }
}

fn material(
    src: &Source,
    i: usize,
    out: &mut Out,
    pictures: &mut HashMap<(usize, usize), i64>,
) -> Res<i64> {
    let m = &src.root["materials"][i];
    let pbr = &m["pbrMetallicRoughness"];
    let [r, g, b, a] = numbers(&pbr["baseColorFactor"], [1.; 4]);
    let metal = pbr["metallicFactor"].as_f64().unwrap_or(1.);
    let rough = pbr["roughnessFactor"].as_f64().unwrap_or(1.);
    let glow = numbers(&m["emissiveFactor"], [0.; 3]);
    let strength = m["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"]
        .as_f64()
        .unwrap_or(1.);
    let a = if m["alphaMode"].as_str() == Some("BLEND") {
        a
    } else {
        1.
    };
    let name = m["name"]
        .as_str()
        .map_or_else(|| format!("Material{i}"), str::to_owned);
    let shine = (1. - rough).powi(2) * 100.;
    let id = out.put(
        "Material",
        &name,
        "Material",
        "",
        vec![
            one("Version", 102),
            one("ShadingModel", "Phong"),
            one("MultiLayer", 0),
            n("Properties70", vec![]).with(vec![
                color("DiffuseColor", [r, g, b]),
                real("DiffuseFactor", 1.),
                color("EmissiveColor", glow),
                real("EmissiveFactor", strength),
                color("AmbientColor", [0.; 3]),
                real("AmbientFactor", 0.),
                color("TransparentColor", [1. - a; 3]),
                real("TransparencyFactor", 1. - a),
                real("Opacity", a),
                color("SpecularColor", [1.; 3]),
                real("SpecularFactor", 0.25),
                real("Shininess", shine),
                real("ShininessExponent", shine),
                color("ReflectionColor", [1.; 3]),
                real("ReflectionFactor", metal),
            ]),
        ],
    );
    let packed = &pbr["metallicRoughnessTexture"];
    // Roughness and metal share a picture in GLB, FBX wants one each.
    for (from, channel, tail, keys) in [
        (&pbr["baseColorTexture"], 3, "color", &["DiffuseColor"][..]),
        (&m["normalTexture"], 3, "normal", &["NormalMap"]),
        (&m["emissiveTexture"], 3, "glow", &["EmissiveColor"]),
        (packed, 1, "roughness", &["ShininessExponent"]),
        (packed, 2, "metallic", &["ReflectionFactor"]),
    ] {
        let Some(image) = src.image(from) else {
            continue;
        };
        if channel != 3 && out.pictures == Pictures::Packed {
            continue;
        }
        let id_of = match pictures.get(&(image, channel)) {
            Some(&id) => id,
            None => {
                let png = if channel == 3 {
                    src.picture(image)?.to_vec()
                } else {
                    src.channel(image, channel)?
                };
                let id = out.picture(&format!("{name}_{tail}"), png);
                pictures.insert((image, channel), id);
                id
            }
        };
        for key in keys {
            out.feed(id_of, id, key);
        }
        if tail == "color" && m["alphaMode"].as_str().is_some_and(|v| v != "OPAQUE") {
            out.feed(id_of, id, "TransparentColor");
        }
    }
    Ok(id)
}

type Weight = Vec<(usize, f64)>;
struct Shape {
    id: i64,
    /// Bones and weights of each point.
    weights: Vec<Weight>,
    material: Option<usize>,
}
/// Points that glTF doubles along texture seams become one again.
fn geometry(src: &Source, mesh: usize, name: &str, out: &mut Out) -> Res<Shape> {
    let prim = &src.root["meshes"][mesh]["primitives"][0];
    let get = |key: &str| at(&prim["attributes"][key]);
    let points: Vec<[f64; 3]> = src.rows(get("POSITION").ok_or("mesh without points")?)?;
    let normals: Vec<[f64; 3]> = get("NORMAL").map_or(Ok(vec![]), |i| src.rows(i))?;
    let uvs: Vec<[f64; 2]> = get("TEXCOORD_0").map_or(Ok(vec![]), |i| src.rows(i))?;
    let bones: Vec<[f64; 4]> = get("JOINTS_0").map_or(Ok(vec![]), |i| src.rows(i))?;
    let shares: Vec<[f64; 4]> = get("WEIGHTS_0").map_or(Ok(vec![]), |i| src.rows(i))?;
    let corners: Vec<usize> = match at(&prim["indices"]) {
        Some(i) => src
            .rows::<1>(i)?
            .into_iter()
            .map(|v| v[0] as usize)
            .collect(),
        None => (0..points.len()).collect(),
    };
    if corners.iter().any(|&c| c >= points.len()) {
        return Err("GLB face points outside its mesh".into());
    }
    let mut known = HashMap::<([u64; 3], [u64; 4], [u64; 4]), i32>::new();
    let mut spots: Vec<f64> = vec![];
    let mut weights: Vec<Weight> = vec![];
    let mut add = |c: usize| {
        spots.extend(points[c].map(|v| v * CM));
        let mut w: Weight = vec![];
        if let (Some(b), Some(s)) = (bones.get(c), shares.get(c)) {
            for k in (0..4).filter(|&k| s[k] > 0.) {
                w.push((b[k] as usize, s[k]));
            }
        }
        weights.push(w);
        weights.len() as i32 - 1
    };
    let bits = |v: f64| (v + 0.).to_bits();
    let mut welded = vec![];
    let mut seen = HashSet::new();
    for t in corners.as_chunks::<3>().0 {
        let mut ids = t.map(|c| {
            let key = (
                points[c].map(bits),
                bones.get(c).map_or([0; 4], |v| v.map(bits)),
                shares.get(c).map_or([0; 4], |v| v.map(bits)),
            );
            *known.entry(key).or_insert_with(|| add(c))
        });
        // A sheet with two sides needs its own points for the second.
        let mut key = ids;
        key.sort_unstable();
        if !seen.insert(key) {
            ids = t.map(&mut add);
        }
        welded.extend([ids[0], ids[1], !ids[2]]);
    }
    let layer = |node: &'static str, how: &str, inside: Vec<N>| {
        n(node, vec![0.into()])
            .with(vec![
                one("Version", 101),
                one(
                    "Name",
                    if node == "LayerElementUV" {
                        "UVMap"
                    } else {
                        ""
                    },
                ),
                one(
                    "MappingInformationType",
                    if how.is_empty() {
                        "AllSame"
                    } else {
                        "ByPolygonVertex"
                    },
                ),
                one(
                    "ReferenceInformationType",
                    if how == "Direct" {
                        how
                    } else {
                        "IndexToDirect"
                    },
                ),
            ])
            .with(inside)
    };
    let mut parts = vec![
        n("Properties70", vec![]),
        one("GeometryVersion", 124),
        n("Vertices", vec![P::Reals(spots)]),
        n("PolygonVertexIndex", vec![P::Ints(welded)]),
    ];
    let mut kinds = vec![];
    if !normals.is_empty() {
        let v = corners.iter().flat_map(|&c| normals[c]).collect();
        parts.push(layer(
            "LayerElementNormal",
            "Direct",
            vec![n("Normals", vec![P::Reals(v)])],
        ));
        kinds.push("LayerElementNormal");
    }
    if !uvs.is_empty() {
        let mut known = HashMap::<[u64; 2], i32>::new();
        let mut list = vec![];
        let index = corners
            .iter()
            .map(|&c| {
                *known.entry(uvs[c].map(bits)).or_insert_with(|| {
                    list.extend([uvs[c][0], 1. - uvs[c][1]]);
                    list.len() as i32 / 2 - 1
                })
            })
            .collect();
        parts.push(layer(
            "LayerElementUV",
            "Index",
            vec![
                n("UV", vec![P::Reals(list)]),
                n("UVIndex", vec![P::Ints(index)]),
            ],
        ));
        kinds.push("LayerElementUV");
    }
    parts.push(layer(
        "LayerElementMaterial",
        "",
        vec![n("Materials", vec![P::Ints(vec![0])])],
    ));
    kinds.push("LayerElementMaterial");
    parts.push(
        n("Layer", vec![0.into()])
            .with(vec![one("Version", 100)])
            .with(
                kinds
                    .into_iter()
                    .map(|k| {
                        n("LayerElement", vec![]).with(vec![one("Type", k), one("TypedIndex", 0)])
                    })
                    .collect(),
            ),
    );
    Ok(Shape {
        id: out.put("Geometry", name, "Geometry", "Mesh", parts),
        weights,
        material: at(&prim["material"]),
    })
}

fn skin(
    src: &Source,
    skin: &Value,
    shape: (&str, i64, &[Weight]),
    models: &[i64],
    out: &mut Out,
) -> Res<Vec<(i64, DMat4)>> {
    let joints: Vec<usize> = list(skin, "joints").iter().filter_map(at).collect();
    let rests: Vec<[f64; 16]> =
        src.rows(at(&skin["inverseBindMatrices"]).ok_or("skin without rest")?)?;
    let (name, geometry, weights) = shape;
    let body = out.put(
        "Deformer",
        name,
        "Deformer",
        "Skin",
        vec![one("Version", 101), one("Link_DeformAcuracy", 50f64)],
    );
    out.link(body, geometry);
    let mut poses = vec![];
    for (k, (&joint, rest)) in joints.iter().zip(&rests).enumerate() {
        let mut inverse = DMat4::from_cols_array(rest);
        inverse.w_axis = (inverse.w_axis.truncate() * CM).extend(1.);
        let bone = inverse.inverse();
        poses.push((models[joint], bone));
        let mine: Vec<(i32, f64)> = weights
            .iter()
            .enumerate()
            .filter_map(|(i, w)| {
                let sum: f64 = w.iter().filter(|w| w.0 == k).map(|w| w.1).sum();
                (sum > 0.).then_some((i as i32, sum))
            })
            .collect();
        let bone_name = src.root["nodes"][joint]["name"].as_str().unwrap_or("bone");
        let mut inside = vec![
            one("Version", 100),
            n("UserData", vec!["".into(), "".into()]),
        ];
        if !mine.is_empty() {
            inside.push(n(
                "Indexes",
                vec![P::Ints(mine.iter().map(|m| m.0).collect())],
            ));
            inside.push(n(
                "Weights",
                vec![P::Reals(mine.iter().map(|m| m.1).collect())],
            ));
        }
        inside.push(n(
            "Transform",
            vec![P::Reals(inverse.to_cols_array().into())],
        ));
        inside.push(n(
            "TransformLink",
            vec![P::Reals(bone.to_cols_array().into())],
        ));
        let id = out.put("Deformer", bone_name, "SubDeformer", "Cluster", inside);
        out.link(id, body);
        out.link(models[joint], id);
    }
    Ok(poses)
}

fn clip(src: &Source, clip: &Value, models: &[i64], out: &mut Out) -> Res<(String, i64)> {
    let name = clip["name"].as_str().unwrap_or("Clip").to_owned();
    let mut tracks = vec![];
    let mut end = 0f64;
    for c in list(clip, "channels") {
        let s = &clip["samplers"][at(&c["sampler"]).ok_or("channel without sampler")?];
        let times: Vec<[f64; 1]> = src.rows(at(&s["input"]).ok_or("sampler without times")?)?;
        let node = at(&c["target"]["node"]).ok_or("channel without node")?;
        let values = at(&s["output"]).ok_or("sampler without values")?;
        end = end.max(times.last().map_or(0., |t| t[0]));
        tracks.push((
            node,
            c["target"]["path"].as_str().unwrap_or(""),
            times,
            values,
        ));
    }
    let stop = (end * TICKS).round() as i64;
    let span = |a: &str, b: &str| vec![time(a, 0), time(b, stop)];
    let mut spans = span("LocalStart", "LocalStop");
    spans.extend(span("ReferenceStart", "ReferenceStop"));
    let stack = out.put(
        "AnimationStack",
        &name,
        "AnimStack",
        "",
        vec![n("Properties70", vec![]).with(spans)],
    );
    let layer = out.put("AnimationLayer", &name, "AnimLayer", "", vec![]);
    out.link(layer, stack);
    for (node, path, times, values) in tracks {
        let times: Vec<f64> = times.into_iter().map(|t| t[0]).collect();
        let (key, tag, keys): (_, _, Vec<(f64, DVec3)>) = match path {
            "rotation" => {
                let q: Vec<DQuat> = src
                    .rows::<4>(values)?
                    .into_iter()
                    .map(|v| DQuat::from_array(v).normalize())
                    .collect();
                let mut keys: Vec<(f64, DVec3)> = vec![];
                let mut put = |t: f64, q: DQuat| {
                    let e = degrees(q);
                    let e = keys.last().map_or(e, |k: &(f64, DVec3)| follow(e, k.1));
                    keys.push((t, e));
                };
                // Straight lines between angles are not straight turns, so
                // the way between two keys is written out.
                for (i, &t) in times.iter().enumerate() {
                    put(t, q[i]);
                    let Some(&next) = times.get(i + 1) else { break };
                    if q[i].dot(q[i + 1]).abs() > 1. - 1e-9 {
                        continue;
                    }
                    let mut frame = (t * RATE).floor() + 1.;
                    while frame / RATE < next - 1e-4 {
                        if frame / RATE > t + 1e-4 {
                            let k = (frame / RATE - t) / (next - t);
                            put(frame / RATE, q[i].slerp(q[i + 1], k));
                        }
                        frame += 1.;
                    }
                }
                ("Lcl Rotation", "R", keys)
            }
            "translation" | "scale" => {
                let k = if path == "scale" { 1. } else { CM };
                let v = src
                    .rows::<3>(values)?
                    .into_iter()
                    .map(|v| DVec3::from(v) * k);
                let (key, tag) = if path == "scale" {
                    ("Lcl Scaling", "S")
                } else {
                    ("Lcl Translation", "T")
                };
                (key, tag, times.iter().copied().zip(v).collect())
            }
            _ => continue,
        };
        let Some(&(_, first)) = keys.first() else {
            continue;
        };
        let axes = ["d|X", "d|Y", "d|Z"];
        let curve = out.put(
            "AnimationCurveNode",
            tag,
            "AnimCurveNode",
            "",
            vec![
                n("Properties70", vec![]).with(
                    axes.iter()
                        .zip(first.to_array())
                        .map(|(a, v)| real(a, v))
                        .collect(),
                ),
            ],
        );
        out.link(curve, layer);
        out.feed(curve, models[node], key);
        for (a, axis) in axes.iter().enumerate() {
            let still = keys.iter().all(|k| (k.1[a] - first[a]).abs() < 1e-6);
            let kept: Vec<&(f64, DVec3)> = if still {
                vec![&keys[0], &keys[keys.len() - 1]]
            } else {
                keys.iter().collect()
            };
            let mut ticks: Vec<i64> = kept.iter().map(|k| (k.0 * TICKS).round() as i64).collect();
            let mut line: Vec<f32> = kept.iter().map(|k| k.1[a] as f32).collect();
            if ticks.len() == 2 && ticks[0] == ticks[1] {
                ticks.pop();
                line.pop();
            }
            let count = ticks.len() as i32;
            // Linear between keys.
            let flags = 1 << 2 | 1 << 8 | 1 << 13 | 1 << 14;
            let id = out.put(
                "AnimationCurve",
                "",
                "AnimCurve",
                "",
                vec![
                    one("Default", first[a]),
                    one("KeyVer", 4008),
                    n("KeyTime", vec![P::Longs(ticks)]),
                    n("KeyValueFloat", vec![P::Floats(line)]),
                    n("KeyAttrFlags", vec![P::Ints(vec![flags])]),
                    n(
                        "KeyAttrDataFloat",
                        vec![P::Floats(vec![0., 0., 9.419_963e-30, 0.])],
                    ),
                    n("KeyAttrRefCount", vec![P::Ints(vec![count])]),
                ],
            );
            out.feed(id, curve, axis);
        }
    }
    Ok((name, stop))
}

/// Where the pictures of a file are.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Pictures {
    #[default]
    Inside,
    /// Files beside it.
    Beside,
    /// The same, but roughness and metal are packed the way an engine wants
    /// them, which FBX has no name for.
    Packed,
}
/// An FBX with everything the GLB holds.
pub(crate) fn from_glb(glb: &[u8], pictures: Pictures) -> Res<Vec<u8>> {
    let src = Source::open(glb)?;
    let mut out = Out {
        pictures,
        ..Out::default()
    };
    let nodes = list(&src.root, "nodes");
    let bones: HashSet<usize> = list(&src.root, "skins")
        .iter()
        .flat_map(|s| list(s, "joints"))
        .filter_map(at)
        .collect();
    let mut models = vec![];
    for (i, node) in nodes.iter().enumerate() {
        let name = node["name"]
            .as_str()
            .map_or_else(|| format!("Node{i}"), str::to_owned);
        let bone = bones.contains(&i);
        let kind = if bone {
            "LimbNode"
        } else if node["mesh"].is_u64() {
            "Mesh"
        } else {
            "Null"
        };
        let p = placed(node);
        let id = out.put(
            "Model",
            &name,
            "Model",
            kind,
            vec![
                one("Version", 232),
                n("Properties70", vec![]).with(vec![
                    triple("Lcl Translation", p.at * CM),
                    triple("Lcl Rotation", degrees(p.turn)),
                    triple("Lcl Scaling", p.size),
                    int("DefaultAttributeIndex", 0),
                    set("InheritType", "enum", "", "", vec![1.into()]),
                ]),
                one("MultiLayer", 0),
                one("MultiTake", 0),
                n("Shading", vec![P::Flag(true)]),
                one("Culling", "CullingOff"),
            ],
        );
        if kind != "Mesh" {
            let (flag, inside) = if bone {
                ("Skeleton", vec![double("Size", 1.)])
            } else {
                ("Null", vec![])
            };
            let a = out.put(
                "NodeAttribute",
                &name,
                "NodeAttribute",
                kind,
                vec![
                    n("Properties70", vec![]).with(inside),
                    one("TypeFlags", flag),
                ],
            );
            out.link(a, id);
        }
        models.push(id);
    }
    let mut parent = vec![0; nodes.len()];
    for (i, node) in nodes.iter().enumerate() {
        for c in list(node, "children").iter().filter_map(at) {
            parent[c] = models[i];
        }
    }
    for (id, p) in models.iter().zip(&parent) {
        out.link(*id, *p);
    }

    let mut shapes = HashMap::<usize, Shape>::new();
    let mut materials = BTreeMap::<usize, i64>::new();
    let mut pictures = HashMap::new();
    let mut poses = BTreeMap::<i64, DMat4>::new();
    for (i, node) in nodes.iter().enumerate() {
        crate::operation::checkpoint()?;
        let Some(mesh) = at(&node["mesh"]) else {
            continue;
        };
        let name = node["name"].as_str().unwrap_or("Mesh");
        // Copies share their shape, a skinned one is always its own.
        let shape = match shapes.entry(mesh) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => e.insert(geometry(&src, mesh, name, &mut out)?),
        };
        out.link(shape.id, models[i]);
        if let Some(m) = shape.material {
            let id = match materials.get(&m) {
                Some(&id) => id,
                None => {
                    let id = material(&src, m, &mut out, &mut pictures)?;
                    materials.insert(m, id);
                    id
                }
            };
            out.link(id, models[i]);
        }
        if let Some(k) = at(&node["skin"]) {
            let bones = skin(
                &src,
                &src.root["skins"][k],
                (name, shape.id, &shape.weights),
                &models,
                &mut out,
            )?;
            poses.insert(models[i], placed(node).matrix());
            poses.extend(bones);
        }
    }
    if !poses.is_empty() {
        let mut inside = vec![
            one("Type", "BindPose"),
            one("Version", 100),
            one("NbPoseNodes", poses.len() as i32),
        ];
        inside.extend(poses.iter().map(|(id, m)| {
            n("PoseNode", vec![]).with(vec![
                one("Node", *id),
                n("Matrix", vec![P::Reals(m.to_cols_array().into())]),
            ])
        }));
        out.put("Pose", "Bind", "Pose", "BindPose", inside);
    }
    let mut takes = vec![];
    for c in list(&src.root, "animations") {
        crate::operation::checkpoint()?;
        takes.push(clip(&src, c, &models, &mut out)?);
    }
    file(out, &takes)
}

fn file(out: Out, takes: &[(String, i64)]) -> Res<Vec<u8>> {
    let stamp = [
        ("Year", 1970),
        ("Month", 1),
        ("Day", 1),
        ("Hour", 10),
        ("Minute", 0),
        ("Second", 0),
        ("Millisecond", 0),
    ];
    let maker = format!("JoltCAD {}", env!("CARGO_PKG_VERSION"));
    let mut counts = BTreeMap::<&'static str, i32>::new();
    for o in &out.objects {
        *counts.entry(o.name).or_default() += 1;
    }
    let mut kinds =
        vec![n("ObjectType", vec!["GlobalSettings".into()]).with(vec![one("Count", 1)])];
    kinds.extend(
        counts
            .iter()
            .map(|(k, c)| n("ObjectType", vec![(*k).into()]).with(vec![one("Count", *c)])),
    );
    let total = counts.values().sum::<i32>() + 1;
    let stop = takes.iter().map(|t| t.1).max().unwrap_or(0);
    let first = takes.first().map_or("", |t| t.0.as_str());
    let root = [
        n("FBXHeaderExtension", vec![]).with(vec![
            one("FBXHeaderVersion", 1003),
            one("FBXVersion", 7400),
            one("EncryptionType", 0),
            n("CreationTimeStamp", vec![])
                .with(vec![one("Version", 1000)])
                .with(stamp.map(|(k, v)| one(k, v)).into()),
            one("Creator", maker.as_str()),
        ]),
        // Fixed values: the reader checks the end of the file against them.
        n(
            "FileId",
            vec![P::Raw(vec![
                0x28, 0xb3, 0x2a, 0xeb, 0xb6, 0x24, 0xcc, 0xc2, 0xbf, 0xc8, 0xb0, 0x2a, 0xa9, 0x2b,
                0xfc, 0xf1,
            ])],
        ),
        one("CreationTime", "1970-01-01 10:00:00:000"),
        one("Creator", maker.as_str()),
        n("GlobalSettings", vec![]).with(vec![
            one("Version", 1000),
            n("Properties70", vec![]).with(vec![
                int("UpAxis", 1),
                int("UpAxisSign", 1),
                int("FrontAxis", 2),
                int("FrontAxisSign", 1),
                int("CoordAxis", 0),
                int("CoordAxisSign", 1),
                int("OriginalUpAxis", 1),
                int("OriginalUpAxisSign", 1),
                double("UnitScaleFactor", 1.),
                double("OriginalUnitScaleFactor", 1.),
                set("TimeMode", "enum", "", "", vec![6.into()]),
                time("TimeSpanStart", 0),
                time("TimeSpanStop", stop),
                double("CustomFrameRate", RATE),
            ]),
        ]),
        n("Documents", vec![]).with(vec![
            one("Count", 1),
            n(
                "Document",
                vec![999_999i64.into(), "Scene".into(), "Scene".into()],
            )
            .with(vec![
                n("Properties70", vec![]).with(vec![set(
                    "ActiveAnimStackName",
                    "KString",
                    "",
                    "",
                    vec![first.into()],
                )]),
                one("RootNode", 0i64),
            ]),
        ]),
        n("References", vec![]),
        n("Definitions", vec![])
            .with(vec![one("Version", 100), one("Count", total)])
            .with(kinds),
        n("Objects", vec![]).with(out.objects),
        n("Connections", vec![]).with(out.links),
        n("Takes", vec![]).with(vec![one("Current", first)]).with(
            takes
                .iter()
                .map(|(name, stop)| {
                    n("Take", vec![name.as_str().into()]).with(vec![
                        one("FileName", format!("{name}.tak")),
                        n("LocalTime", vec![0i64.into(), (*stop).into()]),
                        n("ReferenceTime", vec![0i64.into(), (*stop).into()]),
                    ])
                })
                .collect(),
        ),
    ];
    let mut bytes = b"Kaydara FBX Binary  \0\x1a\0".to_vec();
    bytes.extend(7400u32.to_le_bytes());
    for r in &root {
        r.write(&mut bytes)?;
    }
    bytes.extend([0; 13]);
    bytes.extend([
        0xfa, 0xbc, 0xab, 0x09, 0xd0, 0xc8, 0xd4, 0x66, 0xb1, 0x76, 0xfb, 0x83, 0x1c, 0xf7, 0x26,
        0x7e,
    ]);
    bytes.extend([0; 4]);
    bytes.resize(bytes.len() + 16 - bytes.len() % 16, 0);
    bytes.extend(7400u32.to_le_bytes());
    bytes.extend([0; 120]);
    bytes.extend([
        0xf8, 0x5a, 0x8c, 0x6a, 0xde, 0xf5, 0xd9, 0x7e, 0xec, 0xe9, 0x0c, 0xe3, 0x75, 0x8f, 0x29,
        0x0b,
    ]);
    Ok(bytes)
}
