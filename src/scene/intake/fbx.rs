//! Binary FBX 7.1 to 7.7: polygon meshes, materials and pictures, placed by
//! the full transform chain of every node.
use super::{Model, Part, Res, Skin, Surface};
use glam::{EulerRot, Mat3, Mat4, Quat, Vec3};
use std::collections::HashMap;

#[derive(Debug)]
enum Value<'a> {
    Int(i64),
    Real(f64),
    Text(&'a str),
    Raw(&'a [u8]),
    Ints(Vec<i64>),
    Reals(Vec<f64>),
}
impl Value<'_> {
    fn real(&self) -> Option<f64> {
        match self {
            Self::Int(v) => Some(*v as f64),
            Self::Real(v) => Some(*v),
            _ => None,
        }
    }
    fn int(&self) -> Option<i64> {
        match self {
            Self::Int(v) => Some(*v),
            _ => None,
        }
    }
    fn text(&self) -> &str {
        match self {
            // "Body\0\x01Model" keeps the class after a separator.
            Self::Text(s) => s.split('\0').next().unwrap_or(""),
            _ => "",
        }
    }
}
#[derive(Debug)]
struct Node<'a> {
    name: &'a str,
    values: Vec<Value<'a>>,
    children: Vec<Node<'a>>,
}
impl<'a> Node<'a> {
    fn child(&self, name: &str) -> Option<&Node<'a>> {
        self.children.iter().find(|n| n.name == name)
    }
    fn all<'s>(&'s self, name: &'s str) -> impl Iterator<Item = &'s Node<'a>> {
        self.children.iter().filter(move |n| n.name == name)
    }
    fn id(&self) -> i64 {
        self.values.first().and_then(Value::int).unwrap_or(0)
    }
    fn label(&self) -> &str {
        self.values.get(1).map_or("", Value::text)
    }
    fn word(&self, name: &str) -> &str {
        self.child(name)
            .and_then(|n| n.values.first())
            .map_or("", Value::text)
    }
    fn reals(&self, name: &str) -> Vec<f64> {
        match self.child(name).and_then(|n| n.values.first()) {
            Some(Value::Reals(v)) => v.clone(),
            Some(Value::Ints(v)) => v.iter().map(|&i| i as f64).collect(),
            _ => vec![],
        }
    }
    fn ints(&self, name: &str) -> Vec<i64> {
        match self.child(name).and_then(|n| n.values.first()) {
            Some(Value::Ints(v)) => v.clone(),
            _ => vec![],
        }
    }
    /// Numbers of a `P` row in Properties70.
    fn property(&self, name: &str) -> Option<Vec<f64>> {
        self.child("Properties70")?
            .all("P")
            .find(|p| p.values.first().is_some_and(|v| v.text() == name))
            .map(|p| p.values.iter().skip(4).filter_map(Value::real).collect())
    }
    fn triple(&self, name: &str, default: f32) -> Vec3 {
        match self.property(name).as_deref() {
            Some([x, y, z, ..]) => Vec3::new(*x as f32, *y as f32, *z as f32),
            _ => Vec3::splat(default),
        }
    }
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    wide: bool,
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let b = self
            .at
            .checked_add(n)
            .and_then(|end| self.data.get(self.at..end))
            .ok_or("short FBX file")?;
        self.at += n;
        Ok(b)
    }
    fn u32(&mut self) -> Res<usize> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize)
    }
    fn size(&mut self) -> Res<usize> {
        if self.wide {
            Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()) as usize)
        } else {
            self.u32()
        }
    }
    fn node(&mut self, depth: usize) -> Res<Option<Node<'a>>> {
        if depth > 32 {
            return Err("FBX nested too deeply".into());
        }
        let end = self.size()?;
        let count = self.size()?;
        self.size()?;
        let len = self.take(1)?[0] as usize;
        let name = std::str::from_utf8(self.take(len)?).unwrap_or("?");
        if end == 0 {
            return Ok(None);
        }
        if end > self.data.len() || count > 1 << 20 {
            return Err("damaged FBX node".into());
        }
        let mut values = Vec::with_capacity(count.min(16));
        for _ in 0..count {
            values.push(self.value()?);
        }
        let mut children = vec![];
        while self.at < end {
            match self.node(depth + 1)? {
                Some(n) => children.push(n),
                None => break,
            }
        }
        self.at = end;
        Ok(Some(Node {
            name,
            values,
            children,
        }))
    }
    fn value(&mut self) -> Res<Value<'a>> {
        Ok(match self.take(1)?[0] {
            b'Y' => Value::Int(i16::from_le_bytes(self.take(2)?.try_into().unwrap()) as i64),
            b'C' | b'B' => Value::Int(self.take(1)?[0] as i64),
            b'I' => Value::Int(i32::from_le_bytes(self.take(4)?.try_into().unwrap()) as i64),
            b'L' => Value::Int(i64::from_le_bytes(self.take(8)?.try_into().unwrap())),
            b'F' => Value::Real(f32::from_le_bytes(self.take(4)?.try_into().unwrap()) as f64),
            b'D' => Value::Real(f64::from_le_bytes(self.take(8)?.try_into().unwrap())),
            b'S' => {
                let n = self.u32()?;
                Value::Text(std::str::from_utf8(self.take(n)?).unwrap_or(""))
            }
            b'R' => {
                let n = self.u32()?;
                Value::Raw(self.take(n)?)
            }
            kind @ (b'f' | b'd' | b'l' | b'i' | b'b' | b'c') => {
                let count = self.u32()?;
                let packed = self.u32()? == 1;
                let bytes = self.u32()?;
                let raw = self.take(bytes)?;
                let size = match kind {
                    b'd' | b'l' => 8,
                    b'f' | b'i' => 4,
                    _ => 1,
                };
                let want = count
                    .checked_mul(size)
                    .filter(|&n| n <= 512 << 20)
                    .ok_or("FBX list too large")?;
                let open;
                let data = if packed {
                    open = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(raw, want)
                        .map_err(|_| "damaged FBX list")?;
                    &open[..]
                } else {
                    raw
                };
                if data.len() < want {
                    return Err("short FBX list".into());
                }
                let ints = |f: &dyn Fn(&[u8]) -> i64| {
                    Value::Ints(data[..want].chunks_exact(size).map(f).collect())
                };
                let reals = |f: &dyn Fn(&[u8]) -> f64| {
                    Value::Reals(data[..want].chunks_exact(size).map(f).collect())
                };
                match kind {
                    b'd' => reals(&|b| f64::from_le_bytes(b.try_into().unwrap())),
                    b'f' => reals(&|b| f32::from_le_bytes(b.try_into().unwrap()) as f64),
                    b'l' => ints(&|b| i64::from_le_bytes(b.try_into().unwrap())),
                    b'i' => ints(&|b| i32::from_le_bytes(b.try_into().unwrap()) as i64),
                    _ => ints(&|b| b[0] as i64),
                }
            }
            c => return Err(format!("unknown FBX value {c}")),
        })
    }
}

/// Rotation orders in FBX numbering. The first axis turns first.
fn turn(v: Vec3, order: i64) -> Quat {
    let r = v * std::f32::consts::PI / 180.;
    let (x, y, z) = (r.x, r.y, r.z);
    match order {
        1 => Quat::from_euler(EulerRot::XZYEx, x, z, y),
        2 => Quat::from_euler(EulerRot::YZXEx, y, z, x),
        3 => Quat::from_euler(EulerRot::YXZEx, y, x, z),
        4 => Quat::from_euler(EulerRot::ZXYEx, z, x, y),
        5 => Quat::from_euler(EulerRot::ZYXEx, z, y, x),
        _ => Quat::from_euler(EulerRot::XYZEx, x, y, z),
    }
}
fn placed(n: &Node) -> Mat4 {
    let order = n
        .property("RotationOrder")
        .and_then(|v| v.first().copied())
        .unwrap_or(0.) as i64;
    let at = |k: &str| Mat4::from_translation(n.triple(k, 0.));
    let q = |k: &str, order| Mat4::from_quat(turn(n.triple(k, 0.), order));
    let (pivot, center) = (at("RotationPivot"), at("ScalingPivot"));
    let active = n
        .property("RotationActive")
        .is_none_or(|v| v.first() != Some(&0.))
        || n.property("PreRotation").is_some();
    let (pre, post) = if active {
        (q("PreRotation", 0), q("PostRotation", 0))
    } else {
        (Mat4::IDENTITY, Mat4::IDENTITY)
    };
    at("Lcl Translation")
        * at("RotationOffset")
        * pivot
        * pre
        * q("Lcl Rotation", order)
        * post.inverse()
        * pivot.inverse()
        * at("ScalingOffset")
        * center
        * Mat4::from_scale(n.triple("Lcl Scaling", 1.))
        * center.inverse()
}

struct Layer {
    data: Vec<f64>,
    index: Option<Vec<i64>>,
    by: u8,
    width: usize,
}
impl Layer {
    fn read(g: &Node, layer: &str, data: &str, index: &str, width: usize) -> Option<Self> {
        let n = g.child(layer)?;
        let values = n.reals(data);
        if values.is_empty() {
            return None;
        }
        let list = n.ints(index);
        Some(Self {
            data: values,
            index: (n.word("ReferenceInformationType") != "Direct" && !list.is_empty())
                .then_some(list),
            by: match n.word("MappingInformationType") {
                "ByVertice" | "ByVertex" => 1,
                "ByPolygon" => 2,
                "AllSame" => 3,
                _ => 0,
            },
            width,
        })
    }
    fn get(&self, corner: usize, vertex: usize, face: usize) -> Option<&[f64]> {
        let k = match self.by {
            1 => vertex,
            2 => face,
            3 => 0,
            _ => corner,
        };
        let k = match &self.index {
            Some(list) => usize::try_from(*list.get(k)?).ok()?,
            None => k,
        };
        self.data.get(k * self.width..(k + 1) * self.width)
    }
}

pub(super) fn read(bytes: &[u8], mut sibling: impl FnMut(&str) -> Option<Vec<u8>>) -> Res<Model> {
    if bytes.len() < 27 || !bytes.starts_with(b"Kaydara FBX Binary  \0") {
        return Err("only binary FBX is read, export as binary or as GLB".into());
    }
    let version = u32::from_le_bytes(bytes[23..27].try_into().unwrap());
    let mut r = Reader {
        data: bytes,
        at: 27,
        wide: version >= 7500,
    };
    let mut root = Node {
        name: "",
        values: vec![],
        children: vec![],
    };
    while r.at + 13 < bytes.len() {
        match r.node(0)? {
            Some(n) => root.children.push(n),
            None => break,
        }
    }
    let objects = root.child("Objects").ok_or("FBX without objects")?;
    // Child id to its parents, with the property a picture or map feeds.
    let mut up = HashMap::<i64, Vec<(i64, &str)>>::new();
    let mut down = HashMap::<i64, Vec<(i64, &str)>>::new();
    for c in root
        .child("Connections")
        .into_iter()
        .flat_map(|n| n.all("C"))
    {
        let (Some(a), Some(b)) = (
            c.values.get(1).and_then(Value::int),
            c.values.get(2).and_then(Value::int),
        ) else {
            continue;
        };
        let key = c.values.get(3).map_or("", Value::text);
        up.entry(a).or_default().push((b, key));
        down.entry(b).or_default().push((a, key));
    }
    let nodes: HashMap<i64, &Node> = objects.children.iter().map(|n| (n.id(), n)).collect();
    let mut out = Model::default();

    let settings = root.child("GlobalSettings");
    let axis = |key: &str, default: f64| {
        settings
            .and_then(|s| s.property(key))
            .and_then(|v| v.first().copied())
            .unwrap_or(default)
    };
    let side = |key: &str, sign: &str, default: f64| {
        let mut v = Vec3::ZERO;
        v[(axis(key, default) as usize).min(2)] = axis(sign, 1.) as f32;
        v
    };
    // Into the glTF convention the caller converts from: +Y up, +Z front.
    let basis = Mat3::from_cols(
        side("CoordAxis", "CoordAxisSign", 0.),
        side("UpAxis", "UpAxisSign", 1.),
        side("FrontAxis", "FrontAxisSign", 2.),
    )
    .transpose();
    let to = Mat4::from_mat3(basis * (axis("UnitScaleFactor", 1.) as f32 / 100.));

    let mut world = HashMap::<i64, Mat4>::new();
    fn chain(
        id: i64,
        nodes: &HashMap<i64, &Node>,
        up: &HashMap<i64, Vec<(i64, &str)>>,
        world: &mut HashMap<i64, Mat4>,
        depth: usize,
    ) -> Mat4 {
        if let Some(&m) = world.get(&id) {
            return m;
        }
        let Some(n) = nodes.get(&id).filter(|n| n.name == "Model") else {
            return Mat4::IDENTITY;
        };
        let parent = up
            .get(&id)
            .into_iter()
            .flatten()
            .map(|p| p.0)
            .find(|p| nodes.get(p).is_some_and(|n| n.name == "Model"));
        let m = match parent {
            Some(p) if depth < 256 => chain(p, nodes, up, world, depth + 1),
            _ => Mat4::IDENTITY,
        } * placed(n);
        world.insert(id, m);
        m
    }

    let mut pictures = HashMap::<i64, Option<usize>>::new();
    let mut surfaces = HashMap::<i64, usize>::new();
    for m in objects.all("Material") {
        let mut s = Surface {
            name: m.label().into(),
            rough: 0.7,
            ..Surface::default()
        };
        let strength = |key: &str, default: f32| {
            m.property(key)
                .and_then(|v| v.first().copied())
                .map_or(default, |v| v as f32)
        };
        s.color = (m.triple("DiffuseColor", 0.8) * strength("DiffuseFactor", 1.)).to_array();
        s.opacity = strength("Opacity", 1.);
        s.metal = strength("ReflectionFactor", 0.).clamp(0., 1.);
        if let Some(v) = m
            .property("ShininessExponent")
            .and_then(|v| v.first().copied())
        {
            s.rough = 1. - (v.max(0.) as f32 / 100.).sqrt().min(1.);
        }
        s.glow = (m.triple("EmissiveColor", 0.) * strength("EmissiveFactor", 1.)).to_array();
        for &(t, key) in down.get(&m.id()).into_iter().flatten() {
            let Some(tex) = nodes.get(&t).filter(|n| n.name == "Texture") else {
                continue;
            };
            let k = *pictures.entry(t).or_insert_with(|| {
                let video = down
                    .get(&t)
                    .into_iter()
                    .flatten()
                    .filter_map(|(v, _)| nodes.get(v))
                    .find(|n| n.name == "Video");
                let inside =
                    video
                        .and_then(|v| v.child("Content"))
                        .and_then(|c| match c.values.first() {
                            Some(Value::Raw(b)) if !b.is_empty() => Some(b.to_vec()),
                            _ => None,
                        });
                let file = ["RelativeFilename", "FileName", "Filename"]
                    .iter()
                    .flat_map(|k| [Some(*tex), video.copied()].map(|n| n.map_or("", |n| n.word(k))))
                    .find(|s| !s.is_empty())
                    .unwrap_or("")
                    .replace('\\', "/");
                let file = file.rsplit('/').next().unwrap_or("").to_owned();
                match inside.or_else(|| sibling(&file)) {
                    Some(b) => {
                        out.pictures.push(b);
                        Some(out.pictures.len() - 1)
                    }
                    None => {
                        out.missing.push(file);
                        None
                    }
                }
            });
            let Some(k) = k else { continue };
            match key {
                "DiffuseColor" | "Maya|baseColor" | "3dsMax|Parameters|base_color_map" => {
                    s.albedo = Some(k);
                    // The color swatch is a stand-in while a picture is used.
                    s.color = [1.; 3];
                }
                "NormalMap" | "Bump" => s.normal = Some(k),
                "ShininessExponent" | "Shininess" | "Maya|specularRoughness" => {
                    s.rough_map = Some((k, 0))
                }
                "ReflectionFactor" | "Maya|metalness" => s.metal_map = Some((k, 0)),
                "EmissiveColor" => s.glow_map = Some(k),
                "TransparentColor" | "TransparencyFactor" => s.cut = Some((k, 0.5)),
                _ => (),
            }
        }
        surfaces.insert(m.id(), out.surfaces.len());
        out.surfaces.push(s);
    }

    for g in objects.all("Geometry") {
        let points = g.reals("Vertices");
        let corners = g.ints("PolygonVertexIndex");
        if points.is_empty() || corners.is_empty() {
            continue;
        }
        if g.child("LayerElementNormal").is_some() && points.len() % 3 != 0 {
            return Err("damaged FBX vertices".into());
        }
        let normal = Layer::read(g, "LayerElementNormal", "Normals", "NormalsIndex", 3);
        let uv = Layer::read(g, "LayerElementUV", "UV", "UVIndex", 2);
        let slots = g.child("LayerElementMaterial").map(|n| {
            (
                n.ints("Materials"),
                n.word("MappingInformationType") == "AllSame",
            )
        });
        for &(owner, _) in up.get(&g.id()).into_iter().flatten() {
            let Some(model) = nodes.get(&owner).filter(|n| n.name == "Model") else {
                continue;
            };
            let shift = Mat4::from_scale_rotation_translation(
                model.triple("GeometricScaling", 1.),
                turn(model.triple("GeometricRotation", 0.), 0),
                model.triple("GeometricTranslation", 0.),
            );
            let matrix = to * chain(owner, &nodes, &up, &mut world, 0) * shift;
            let bend = Mat3::from_mat4(matrix).inverse().transpose();
            let flip = matrix.determinant() < 0.;
            let mats: Vec<usize> = down
                .get(&owner)
                .into_iter()
                .flatten()
                .filter_map(|(id, _)| surfaces.get(id).copied())
                .collect();
            let mut parts: Vec<(Option<usize>, Part)> = vec![];
            let (mut start, mut face) = (0, 0);
            for i in 0..corners.len() {
                if corners[i] >= 0 {
                    continue;
                }
                let slot = slots
                    .as_ref()
                    .and_then(|(list, same)| list.get(if *same { 0 } else { face }))
                    .and_then(|&k| mats.get(k.max(0) as usize).copied())
                    .or(mats.first().copied());
                let k = match parts.iter().position(|(m, _)| *m == slot) {
                    Some(k) => k,
                    None => {
                        parts.push((
                            slot,
                            Part {
                                name: model.label().into(),
                                normals: normal.is_some().then(Vec::new),
                                uvs: uv.is_some().then(Vec::new),
                                surface: slot,
                                ..Part::default()
                            },
                        ));
                        parts.len() - 1
                    }
                };
                let part = &mut parts[k].1;
                let first = part.positions.len() as u32;
                for (c, &corner) in corners.iter().enumerate().take(i + 1).skip(start) {
                    // The last corner of a face is stored inverted.
                    let v = if corner < 0 { !corner } else { corner } as usize;
                    let p = points
                        .get(v * 3..v * 3 + 3)
                        .ok_or("FBX face points outside its vertices")?;
                    part.positions.push(matrix.transform_point3(Vec3::new(
                        p[0] as f32,
                        p[1] as f32,
                        p[2] as f32,
                    )));
                    if let (Some(l), Some(out)) = (&normal, &mut part.normals) {
                        out.push(l.get(c, v, face).map_or(Vec3::ZERO, |n| {
                            bend * Vec3::new(n[0] as f32, n[1] as f32, n[2] as f32)
                        }));
                    }
                    if let (Some(l), Some(out)) = (&uv, &mut part.uvs) {
                        out.push(
                            l.get(c, v, face)
                                .map_or([0.; 2], |t| [t[0] as f32, 1. - t[1] as f32]),
                        );
                    }
                }
                let n = (i + 1 - start) as u32;
                let mut push = |a: u32, b: u32, c: u32| {
                    let (b, c) = if flip { (c, b) } else { (b, c) };
                    part.indices.extend([first + a, first + b, first + c]);
                };
                if n == 4 {
                    let q = &part.positions[first as usize..];
                    if q[0].distance_squared(q[2]) <= q[1].distance_squared(q[3]) {
                        push(0, 1, 2);
                        push(0, 2, 3);
                    } else {
                        push(0, 1, 3);
                        push(1, 2, 3);
                    }
                } else {
                    for k in 1..n.saturating_sub(1) {
                        push(0, k, k + 1);
                    }
                }
                start = i + 1;
                face += 1;
            }
            out.parts.extend(parts.into_iter().map(|(_, p)| p));
        }
    }
    if objects.all("Deformer").next().is_some() {
        out.skin = Skin::Bind;
    }
    out.clips = objects.all("AnimationStack").count();
    Ok(out)
}
