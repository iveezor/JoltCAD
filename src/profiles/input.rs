//! Validate the native container once. Ranges are checked before any row is
//! borrowed. No sparse or compressed source is interpreted as dense data.
use super::*;

pub(super) fn index(v: &Value, len: usize) -> Res<usize> {
    v.as_u64()
        .and_then(|i| usize::try_from(i).ok())
        .filter(|i| *i < len)
        .ok_or_else(|| "invalid GLB reference or size".into())
}
fn size(v: &Value) -> Res<usize> {
    index(v, MAX_BYTES + 1)
}
fn optional(v: &Value, name: &str) -> Res<usize> {
    v.get(name).map_or(Ok(0), size)
}
pub(super) fn list<'a>(v: &'a Value, name: &str) -> Res<&'a [Value]> {
    v[name]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("missing GLB {name} array"))
}
pub(super) fn optional_list<'a>(v: &'a Value, name: &str) -> Res<&'a [Value]> {
    if v.get(name).is_some() {
        list(v, name)
    } else {
        Ok(&[])
    }
}

fn split(bytes: &[u8]) -> Res<(Value, &[u8])> {
    let word = |i| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
    if bytes.len() < 28
        || bytes.len() > MAX_BYTES
        || &bytes[..4] != b"glTF"
        || word(4) != 2
        || word(8) != bytes.len()
        || &bytes[16..20] != b"JSON"
        || !word(12).is_multiple_of(4)
        || word(12) > bytes.len() - 28
    {
        return Err("expected a native GLB 2.0 of at most 1 GiB".into());
    }
    let end = 20 + word(12);
    if &bytes[end + 4..end + 8] != b"BIN\0"
        || word(end) != bytes.len() - end - 8
        || !word(end).is_multiple_of(4)
    {
        return Err("invalid GLB binary chunk".into());
    }
    let root: Value = serde_json::from_slice(&bytes[20..end]).map_err(|e| e.to_string())?;
    let [buffer] = list(&root, "buffers")? else {
        return Err("expected one internal GLB buffer".into());
    };
    let n = size(&buffer["byteLength"])?;
    if root["asset"]["version"] != "2.0"
        || buffer.get("uri").is_some()
        || n.next_multiple_of(4) != word(end)
    {
        return Err("invalid native GLB buffer size or version".into());
    }
    Ok((root, &bytes[end + 8..end + 8 + n]))
}

#[derive(Clone, Copy)]
pub(super) struct Stream<'a> {
    pub data: &'a [u8],
    pub stride: usize,
    pub width: usize,
    pub count: usize,
    pub ty: u32,
    pub dim: usize,
    pub normalized: bool,
}
impl<'a> Stream<'a> {
    fn read(a: &Value, root: &Value, views: &[&'a [u8]]) -> Res<Self> {
        if a.get("sparse").is_some() || a.get("extensions").is_some() {
            return Err("sparse and extended accessors need a separate decoder".into());
        }
        let view = index(&a["bufferView"], views.len())?;
        let desc = &root["bufferViews"][view];
        let dim = match a["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            Some("MAT4") => 16,
            _ => return Err("unsupported accessor type".into()),
        };
        let ty = size(&a["componentType"])? as u32;
        let component = match ty {
            5120 | BYTE => 1,
            5122 | SHORT => 2,
            UINT | FLOAT => 4,
            _ => return Err("unsupported accessor component".into()),
        };
        let width = component * dim;
        let stride = desc.get("byteStride").map_or(Ok(width), size)?;
        let start = optional(a, "byteOffset")?;
        let count = size(&a["count"])?;
        let normalized = match a.get("normalized") {
            Some(v) => v.as_bool().ok_or("expected boolean normalized flag")?,
            None => false,
        };
        if count == 0
            || count > MAX_FACES * 3
            || stride < width
            || stride > 252
            || !start.is_multiple_of(component)
            || !stride.is_multiple_of(component)
            || (normalized && matches!(ty, FLOAT | UINT))
        {
            return Err("invalid accessor count, alignment or normalization".into());
        }
        let len = (count - 1)
            .checked_mul(stride)
            .and_then(|n| n.checked_add(width))
            .ok_or("accessor size overflow")?;
        let data = views[view]
            .get(start..)
            .and_then(|d| d.get(..len))
            .ok_or("accessor outside its buffer view")?;
        let stream = Self {
            data,
            stride,
            width,
            count,
            ty,
            dim,
            normalized,
        };
        if ty == FLOAT
            && (0..count).any(|i| {
                stream
                    .row(i)
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|b| !f32::from_le_bytes(*b).is_finite())
            })
        {
            return Err("non-finite GLB attribute".into());
        }
        Ok(stream)
    }
    pub fn row(self, i: usize) -> &'a [u8] {
        &self.data[i * self.stride..i * self.stride + self.width]
    }
    pub fn unsigned(self, row: usize, lane: usize) -> u32 {
        let bytes = &self.row(row)[lane * (self.width / self.dim)..];
        match self.ty {
            BYTE => bytes[0] as u32,
            SHORT => u16::from_le_bytes(bytes[..2].try_into().unwrap()) as u32,
            UINT => u32::from_le_bytes(bytes[..4].try_into().unwrap()),
            _ => unreachable!("validated unsigned stream"),
        }
    }
    pub fn xyz(self, i: usize) -> Vec3 {
        let b = self.row(i).as_chunks::<4>().0;
        Vec3::new(
            f32::from_le_bytes(b[0]),
            f32::from_le_bytes(b[1]),
            f32::from_le_bytes(b[2]),
        )
    }
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(super) struct Column {
    pub target: Option<usize>,
    pub name: String,
    pub id: usize,
}
pub(super) struct Primitive {
    pub geometry: usize,
    pub columns: Vec<Column>,
    pub position: usize,
    pub indices: usize,
    pub material: usize,
    pub layout: usize,
    pub opaque: bool,
    pub rigid: Option<usize>,
    pub max_joint: Option<usize>,
}
impl Primitive {
    pub fn faces(&self, doc: &Doc<'_>) -> usize {
        doc.acc[self.indices].count / 3
    }
    pub fn attr(&self, name: &str) -> Option<usize> {
        self.columns
            .iter()
            .find(|c| c.target.is_none() && c.name == name)
            .map(|c| c.id)
    }
    fn bindings(&mut self, acc: &[Stream<'_>]) -> Res<()> {
        let mut sets = Vec::new();
        for c in self.columns.iter().filter(|c| c.target.is_none()) {
            if let Some(suffix) = c.name.strip_prefix("JOINTS_") {
                let w = self
                    .attr(&format!("WEIGHTS_{suffix}"))
                    .ok_or("missing skin weights")?;
                let (j, w) = (acc[c.id], acc[w]);
                if !matches!(j.ty, BYTE | SHORT)
                    || j.dim != 4
                    || j.normalized
                    || w.dim != 4
                    || !(w.ty == FLOAT || matches!(w.ty, BYTE | SHORT) && w.normalized)
                {
                    return Err("unsupported skin weight format".into());
                }
                sets.push((j, w));
            } else if let Some(suffix) = c.name.strip_prefix("WEIGHTS_")
                && self.attr(&format!("JOINTS_{suffix}")).is_none()
            {
                return Err("missing skin joints".into());
            }
        }
        if sets.is_empty() {
            return Ok(());
        }
        let mut rigid = true;
        let mut first = None;
        let mut highest = 0;
        for i in 0..acc[self.position].count {
            if i.is_multiple_of(16384) {
                operation::checkpoint()?;
            }
            let mut sum = 0.;
            let mut influences = 0;
            for &(joints, weights) in &sets {
                for k in 0..4 {
                    let j = joints.unsigned(i, k) as usize;
                    highest = highest.max(j);
                    let w = match weights.ty {
                        FLOAT => {
                            f32::from_le_bytes(weights.row(i)[4 * k..4 * k + 4].try_into().unwrap())
                        }
                        BYTE => weights.unsigned(i, k) as f32 / 255.,
                        _ => weights.unsigned(i, k) as f32 / 65535.,
                    };
                    if !(0.0..=1.0).contains(&w) {
                        return Err("invalid joint weight".into());
                    }
                    if w != 0. {
                        influences += 1;
                        sum += w;
                        rigid &= w == 1. && *first.get_or_insert(j) == j;
                    }
                }
            }
            if (sum - 1.).abs() > 1e-4 {
                return Err("skin weights must sum to one".into());
            }
            rigid &= influences == 1;
        }
        self.max_joint = Some(highest);
        self.rigid = if rigid { first } else { None };
        Ok(())
    }
}

pub(super) struct Doc<'a> {
    pub root: Value,
    pub views: Vec<&'a [u8]>,
    pub acc: Vec<Stream<'a>>,
    pub meshes: Vec<Vec<Primitive>>,
    pub geometries: usize,
}
impl<'a> Doc<'a> {
    pub fn read(bytes: &'a [u8]) -> Res<Self> {
        let (root, bin) = split(bytes)?;
        if list(&root, "scenes")?.len() != 1
            || root["scene"] != 0
            || root.get("extensions").is_some()
            || list(&root, "nodes")?.len() > MAX_PARTS + 256
        {
            return Err(
                "expected one native scene with at most 32768 parts, 128 panels and 256 joints"
                    .into(),
            );
        }
        let mut views = Vec::new();
        for v in list(&root, "bufferViews")? {
            let start = optional(v, "byteOffset")?;
            let n = size(&v["byteLength"])?;
            if v["buffer"] != 0
                || n == 0
                || v.get("extensions").is_some()
                || !start.is_multiple_of(4)
            {
                return Err("expected an aligned internal native view".into());
            }
            views.push(
                bin.get(start..start + n)
                    .ok_or("GLB view outside binary chunk")?,
            );
        }
        let mut acc = Vec::new();
        for a in list(&root, "accessors")? {
            acc.push(Stream::read(a, &root, &views)?);
        }
        let mut families = HashMap::<(usize, usize), Vec<usize>>::new();
        let mut records = Vec::<Vec<Column>>::new();
        let mut layouts = HashMap::new();
        let mut meshes = Vec::new();
        let materials = list(&root, "materials")?;
        for mesh in list(&root, "meshes")? {
            operation::checkpoint()?;
            if mesh.get("extensions").is_some() {
                return Err("unsupported extended mesh".into());
            }
            let mut primitives = Vec::new();
            for p in list(mesh, "primitives")? {
                if p.get("mode").is_some_and(|v| *v != 4) || p.get("extensions").is_some() {
                    return Err("delivery requires uncompressed indexed triangle primitives".into());
                }
                let indices = index(&p["indices"], acc.len())?;
                let idx = acc[indices];
                let material = index(&p["material"], materials.len())?;
                let mat = &materials[material];
                let opaque = mat
                    .get("alphaMode")
                    .is_none_or(|m| m == "OPAQUE" || m == "MASK")
                    && mat["extensions"]
                        .get("KHR_materials_transmission")
                        .is_none();
                let position = index(&p["attributes"]["POSITION"], acc.len())?;
                let pos = acc[position];
                if pos.ty != FLOAT
                    || pos.dim != 3
                    || !matches!(idx.ty, BYTE | SHORT | UINT)
                    || idx.normalized
                    || idx.dim != 1
                    || !idx.count.is_multiple_of(3)
                {
                    return Err("unsupported position or index stream".into());
                }
                let restart = match idx.ty {
                    BYTE => 255,
                    SHORT => 65535,
                    _ => u32::MAX,
                };
                if (0..idx.count).any(|i| {
                    let v = idx.unsigned(i, 0);
                    v == restart || v as usize >= pos.count
                }) {
                    return Err("invalid triangle index or primitive restart".into());
                }
                let mut columns = Vec::new();
                let mut layout = Vec::new();
                for (target, fields) in std::iter::once((None, &p["attributes"])).chain(
                    optional_list(p, "targets")?
                        .iter()
                        .enumerate()
                        .map(|(i, t)| (Some(i), t)),
                ) {
                    for (name, id) in fields.as_object().ok_or("expected vertex attributes")? {
                        let id = index(id, acc.len())?;
                        let s = acc[id];
                        if s.count != pos.count || s.dim > 4 || s.ty == UINT {
                            return Err("mismatched or unsupported vertex stream".into());
                        }
                        columns.push(Column {
                            target,
                            name: name.clone(),
                            id,
                        });
                        layout.push((target, name.clone(), s.ty, s.dim, s.normalized));
                    }
                }
                // The same positions and indices can be used by a plain
                // material and a normal-mapped one, which adds TANGENT.
                // Reindex their union once. Conflicting semantics and morph
                // sets retain independent remaps.
                let key = (indices, position);
                let matched = families.get(&key).and_then(|ids| {
                    ids.iter().copied().find(|&id| {
                        records[id] == columns
                            || columns.iter().all(|c| c.target.is_none())
                                && records[id].iter().all(|c| {
                                    c.target.is_none()
                                        && columns
                                            .iter()
                                            .all(|other| c.name != other.name || c.id == other.id)
                                })
                    })
                });
                let geometry = if let Some(id) = matched {
                    for c in &columns {
                        if !records[id].contains(c) {
                            records[id].push(c.clone());
                        }
                    }
                    id
                } else {
                    let next = records.len();
                    records.push(columns.clone());
                    families.entry(key).or_default().push(next);
                    next
                };
                let next = layouts.len();
                let layout = *layouts.entry(layout).or_insert(next);
                let mut prim = Primitive {
                    geometry,
                    columns,
                    position,
                    indices,
                    material,
                    layout,
                    opaque,
                    rigid: None,
                    max_joint: None,
                };
                prim.bindings(&acc)?;
                primitives.push(prim);
            }
            if primitives.is_empty() {
                return Err("mesh has no primitives".into());
            }
            meshes.push(primitives);
        }
        for p in meshes.iter_mut().flatten() {
            if records[p.geometry].len() != p.columns.len() {
                p.columns.clone_from(&records[p.geometry]);
            }
        }
        Ok(Self {
            root,
            views,
            acc,
            meshes,
            geometries: records.len(),
        })
    }
}
