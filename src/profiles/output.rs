//! Rebuild only the index spaces that may change. Image, skin and animation
//! data are copied from the validated views and retain shared accessor IDs.
use super::*;
use input::{index, list, optional_list};
use records::Packed;

pub(super) struct Built {
    pub bytes: Vec<u8>,
    pub ranges: Value,
    pub counts: Vec<Counts>,
    pub meshes: usize,
    pub binary_bytes: usize,
    pub decoded_bytes: usize,
    pub compressed_views: usize,
    pub quant_error: f64,
    pub required: Value,
}

struct Destination<'a> {
    node: usize,
    mesh: usize,
    name: &'a str,
}

#[derive(Default)]
struct Writer {
    bin: Vec<u8>,
    views: Vec<Value>,
    acc: Vec<Value>,
    view_ids: HashMap<usize, usize>,
    acc_ids: HashMap<usize, usize>,
    geometry: HashMap<usize, Value>,
    counts: Vec<Counts>,
    permutations: HashMap<usize, Vec<u32>>,
    decoded: usize,
    compressed_span: usize,
    compressed_views: usize,
    quant_error: f64,
    quantized: bool,
}
fn extension(root: &mut Value, name: &str) -> Res<()> {
    for key in ["extensionsUsed", "extensionsRequired"] {
        if root.get(key).is_none() {
            root[key] = json!([]);
        }
        let entries = root[key]
            .as_array_mut()
            .ok_or("invalid GLB extension list")?;
        if !entries.iter().any(|item| item == name) {
            entries.push(json!(name));
        }
    }
    Ok(())
}
fn reserve(bytes: &mut Vec<u8>, n: usize) -> Res<usize> {
    if n > MAX_BYTES.saturating_sub(bytes.len()) {
        return Err("delivery exceeds 1 GiB".into());
    }
    bytes
        .try_reserve(n)
        .map_err(|_| "insufficient memory for delivery")?;
    Ok(bytes.len())
}

impl Writer {
    fn copy_view(&mut self, doc: &Doc<'_>, id: &Value) -> Res<usize> {
        let id = index(id, doc.views.len())?;
        if let Some(&i) = self.view_ids.get(&id) {
            return Ok(i);
        }
        let mut view = doc.root["bufferViews"][id].clone();
        let bytes = doc.views[id];
        let start = reserve(&mut self.bin, bytes.len())?;
        self.bin.extend_from_slice(bytes);
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        view["byteOffset"] = json!(start);
        let next = self.views.len();
        self.views.push(view);
        self.view_ids.insert(id, next);
        Ok(next)
    }
    fn copy_acc(&mut self, doc: &Doc<'_>, id: &Value) -> Res<usize> {
        let id = index(id, doc.acc.len())?;
        if let Some(&i) = self.acc_ids.get(&id) {
            return Ok(i);
        }
        let mut a = doc.root["accessors"][id].clone();
        a["bufferView"] = json!(self.copy_view(doc, &a["bufferView"])?);
        let next = self.acc.len();
        self.acc.push(a);
        self.acc_ids.insert(id, next);
        Ok(next)
    }
    fn stream(
        &mut self,
        start: usize,
        mut a: Value,
        width: usize,
        target: u32,
        compress: bool,
    ) -> Res<usize> {
        let len = self.bin.len() - start;
        let stride = if target == ARRAY {
            width.next_multiple_of(4)
        } else {
            width
        };
        let count = len / stride;
        if count == 0 || count * stride != len {
            return Err("invalid output stream length".into());
        }
        let mut view = json!({"buffer":0, "byteOffset":start, "byteLength":len, "target":target});
        if stride != width {
            view["byteStride"] = json!(stride);
        }
        if compress {
            let encoded = codecs::meshopt(&self.bin[start..], stride, target == ELEMENT)?;
            // Include the cost of the extension descriptor. Tiny streams stay
            // plain when compression would increase their transfer size.
            if encoded.len() + 152 < len {
                let mode = if target == ELEMENT {
                    "INDICES"
                } else {
                    "ATTRIBUTES"
                };
                view["buffer"] = json!(1);
                view["byteOffset"] = json!(self.decoded);
                view["extensions"]["EXT_meshopt_compression"] = json!({
                    "buffer":0, "byteOffset":start, "byteLength":encoded.len(),
                    "byteStride":stride, "count":count, "mode":mode,
                });
                self.decoded += len.next_multiple_of(4);
                self.compressed_span += encoded.len().next_multiple_of(4);
                self.compressed_views += 1;
                self.bin.truncate(start);
                self.bin.extend_from_slice(&encoded);
            }
        }
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        a["bufferView"] = json!(self.views.len());
        a["count"] = json!(count);
        a.as_object_mut()
            .ok_or("invalid GLB accessor")?
            .remove("byteOffset");
        self.views.push(view);
        let id = self.acc.len();
        self.acc.push(a);
        Ok(id)
    }

    fn instances(&mut self, parts: &[Part], g: &Group, opts: &Options) -> Res<Value> {
        let mut attrs = json!({});
        for (field, ty, dim) in [
            ("TRANSLATION", "VEC3", 3),
            ("ROTATION", "VEC4", 4),
            ("SCALE", "VEC3", 3),
            ("_SOURCE_ID", "SCALAR", 1),
        ] {
            let start = reserve(&mut self.bin, g.members.len() * dim * 4)?;
            for &i in &g.members {
                let part = &parts[i];
                let trs = part.trs.ok_or("unrepresentable GPU transform")?;
                let id = [part.node as f32];
                let row: &[f32] = match field {
                    "TRANSLATION" => &trs.translation,
                    "ROTATION" => &trs.rotation,
                    "SCALE" => &trs.scale,
                    _ => &id,
                };
                for v in row {
                    self.bin.extend_from_slice(&v.to_le_bytes());
                }
            }
            attrs[field] = json!(self.stream(
                start,
                json!({"type":ty,"componentType":FLOAT}),
                4 * dim,
                ARRAY,
                opts.compress
            )?);
        }
        Ok(json!({"attributes":attrs}))
    }

    fn column(
        &mut self,
        doc: &Doc<'_>,
        inputs: &[(&Primitive, Packed)],
        slot: usize,
        opts: &Options,
    ) -> Res<usize> {
        let col = &inputs[0].0.columns[slot];
        let base = doc.acc[col.id];
        let mut desc = doc.root["accessors"][col.id].clone();
        let quant = opts.quant
            && col.target.is_none()
            && matches!(col.name.as_str(), "NORMAL" | "TANGENT")
            && base.ty == FLOAT;
        let width = if quant { base.dim * 2 } else { base.width };
        let padded = width.next_multiple_of(4);
        let count: usize = inputs.iter().map(|(_, p)| p.rows.len()).sum();
        let start = reserve(&mut self.bin, count * padded)?;
        let bounds =
            col.name == "POSITION" || desc.get("min").is_some() || desc.get("max").is_some();
        let mut lo = [f64::INFINITY; 4];
        let mut hi = [f64::NEG_INFINITY; 4];
        for (prim, packed) in inputs {
            let field = doc.acc[prim.columns[slot].id];
            for (i, &row) in packed.rows.iter().enumerate() {
                if i.is_multiple_of(32768) {
                    operation::checkpoint()?;
                }
                let raw = field.row(row as usize);
                if quant {
                    for b in raw.as_chunks::<4>().0 {
                        let x = f64::from(f32::from_le_bytes(*b));
                        let v = (x * 32767.).round().clamp(-32767., 32767.) as i16;
                        self.quant_error = self.quant_error.max((x - f64::from(v) / 32767.).abs());
                        if self.quant_error > 0.5 / 32767. + f64::EPSILON {
                            return Err("normal or tangent exceeds the SNORM16 error bound".into());
                        }
                        self.bin.extend_from_slice(&v.to_le_bytes());
                    }
                } else {
                    self.bin.extend_from_slice(raw);
                }
                if bounds {
                    let bytes = &self.bin[self.bin.len() - width..];
                    for (i, v) in bytes.chunks_exact(width / base.dim).enumerate() {
                        let value = match if quant { 5122 } else { field.ty } {
                            FLOAT => f32::from_le_bytes(v.try_into().unwrap()) as f64,
                            BYTE => v[0] as f64,
                            5120 => (v[0] as i8) as f64,
                            SHORT => u16::from_le_bytes(v.try_into().unwrap()) as f64,
                            5122 => i16::from_le_bytes(v.try_into().unwrap()) as f64,
                            _ => return Err("unsupported vertex bounds".into()),
                        };
                        lo[i] = lo[i].min(value);
                        hi[i] = hi[i].max(value);
                    }
                }
                self.bin.extend_from_slice(&[0; 3][..padded - width]);
            }
        }
        if quant {
            desc["componentType"] = json!(5122);
            desc["normalized"] = json!(true);
            self.quantized = true;
        }
        if bounds {
            if !quant && base.ty == FLOAT {
                desc["min"] = json!(&lo[..base.dim]);
                desc["max"] = json!(&hi[..base.dim]);
            } else {
                desc["min"] = json!(lo[..base.dim].iter().map(|&v| v as i64).collect::<Vec<_>>());
                desc["max"] = json!(hi[..base.dim].iter().map(|&v| v as i64).collect::<Vec<_>>());
            }
        }
        self.stream(start, desc, width, ARRAY, opts.compress)
    }

    fn primitive(
        &mut self,
        doc: &Doc<'_>,
        sources: &[&Primitive],
        mut template: Value,
        opts: &Options,
        ordered: &[bool],
        shared: &[bool],
    ) -> Res<Value> {
        let first = sources[0];
        let reuse = sources.len() == 1 && shared[first.geometry];
        if reuse && let Some(prev) = self.geometry.get(&first.geometry) {
            for (name, slot) in template["attributes"].as_object_mut().unwrap() {
                *slot = prev["attributes"][name.as_str()].clone();
            }
            template["indices"] = prev["indices"].clone();
            if let Some(v) = prev.get("targets") {
                template["targets"] = v.clone();
            }
            return Ok(template);
        }
        let original_fields = reuse.then(|| template["attributes"].clone());
        let inputs: Vec<_> = sources
            .iter()
            .map(|&p| Ok((p, records::pack(doc, p, opts, !ordered[p.geometry])?)))
            .collect::<Res<_>>()?;
        let vertices: usize = inputs.iter().map(|(_, p)| p.rows.len()).sum();
        let corners: usize = inputs.iter().map(|(_, p)| p.indices.len()).sum();
        let small = vertices <= u16::MAX as usize;
        let width = if small { 2 } else { 4 };
        let mut row_width = 0;
        for (i, c) in first.columns.iter().enumerate() {
            let id = self.column(doc, &inputs, i, opts)?;
            let v = &self.views[self.acc[id]["bufferView"].as_u64().unwrap() as usize];
            row_width += v["byteLength"].as_u64().unwrap() as usize / vertices;
            match c.target {
                Some(t) => template["targets"][t][&c.name] = json!(id),
                None => template["attributes"][&c.name] = json!(id),
            }
        }
        let start = reserve(&mut self.bin, corners * width)?;
        let mut offset = 0;
        for (p, mut packed) in inputs {
            for i in packed.indices {
                let v = i + offset;
                if small {
                    self.bin.extend_from_slice(&(v as u16).to_le_bytes());
                } else {
                    self.bin.extend_from_slice(&v.to_le_bytes());
                }
            }
            offset += packed.rows.len() as u32;
            packed.counts.after = packed.rows.len() * row_width + doc.acc[p.indices].count * width;
            self.counts[p.geometry] = packed.counts;
            if let Some(order) = packed.permutation {
                self.permutations.insert(p.geometry, order);
            }
        }
        let mut desc = doc.root["accessors"][first.indices].clone();
        desc["componentType"] = json!(if small { SHORT } else { UINT });
        // Index bounds are optional and stale after remapping.
        desc.as_object_mut().unwrap().remove("min");
        desc.as_object_mut().unwrap().remove("max");
        template["indices"] = json!(self.stream(start, desc, width, ELEMENT, opts.compress)?);
        if let Some(fields) = original_fields {
            self.geometry.insert(first.geometry, template.clone());
            template["attributes"]
                .as_object_mut()
                .unwrap()
                .retain(|name, _| fields.get(name).is_some());
        }
        Ok(template)
    }

    fn ranges(
        &self,
        doc: &Doc<'_>,
        parts: &[Part],
        g: &Group,
        dest: &mut Value,
        target: Destination<'_>,
    ) {
        let Destination { node, mesh, name } = target;
        let (mut first_tri, mut first_vertex) = (0, 0);
        for (instance, &i) in g.members.iter().enumerate() {
            let part = &parts[i];
            let mut spans = Vec::new();
            for (k, p) in doc.meshes[part.mesh].iter().enumerate() {
                let vertices = self.counts[p.geometry].vertices;
                let triangles = p.faces(doc);
                let mut span = json!({"primitive":k, "material":p.material, "first_tri":first_tri, "triangles":triangles,
                                     "first_vertex":first_vertex,"vertices":vertices});
                if let Some(order) = self.permutations.get(&p.geometry) {
                    span["source_triangles"] = json!(order);
                }
                spans.push(span);
                if g.kind == Kind::Batch {
                    first_tri += triangles;
                    first_vertex += vertices;
                }
            }
            let mut entry = if spans.len() == 1 {
                spans.pop().unwrap()
            } else {
                json!({"primitives":spans,"triangles":part.triangles})
            };
            entry["node"] = json!(node);
            entry["mesh"] = json!(name);
            entry["mesh_index"] = json!(mesh);
            entry["source_node"] = json!(part.node);
            if let Some(s) = part.skin {
                entry["skin"] = json!(s);
            }
            if let Some(j) = part.joint_name(doc) {
                entry["joint"] = json!(j);
            }
            if let Some(c) = part.cell {
                entry["cell"] = json!(c);
            }
            if let Some(reason) = part.locked {
                entry["kept"] = json!(reason);
            }
            if g.kind == Kind::Instances {
                entry["instance"] = json!(instance);
            }
            dest[&part.name] = entry;
        }
    }
}

fn remap_nodes(root: &mut Value, map: &[usize], out: &mut Writer, doc: &Doc<'_>) -> Res<()> {
    let update = |v: &mut Value| -> Res<()> {
        *v = json!(map[index(v, map.len())?]);
        Ok(())
    };
    let ids = root["scenes"][0]["nodes"]
        .as_array_mut()
        .ok_or("invalid root node list")?;
    let mut seen = HashSet::new();
    for id in ids.iter_mut() {
        update(id)?;
    }
    ids.retain(|v| seen.insert(v.as_u64().unwrap()));
    for n in root["nodes"].as_array_mut().unwrap() {
        if let Some(children) = n.get_mut("children").and_then(Value::as_array_mut) {
            for id in children {
                update(id)?;
            }
        }
    }
    if let Some(skins) = root.get_mut("skins").and_then(Value::as_array_mut) {
        for s in skins {
            if let Some(id) = s.get_mut("skeleton") {
                update(id)?;
            }
            for id in s["joints"].as_array_mut().ok_or("invalid skin joints")? {
                update(id)?;
            }
            if let Some(id) = s.get_mut("inverseBindMatrices") {
                *id = json!(out.copy_acc(doc, id)?);
            }
        }
    }
    if let Some(anims) = root.get_mut("animations").and_then(Value::as_array_mut) {
        for a in anims {
            for c in a["channels"]
                .as_array_mut()
                .ok_or("invalid animation channels")?
            {
                update(&mut c["target"]["node"])?;
            }
            for s in a["samplers"]
                .as_array_mut()
                .ok_or("invalid animation samplers")?
            {
                for k in ["input", "output"] {
                    s[k] = json!(out.copy_acc(doc, &s[k])?);
                }
            }
        }
    }
    if let Some(images) = root.get_mut("images").and_then(Value::as_array_mut) {
        for img in images {
            if img.get("uri").is_some() {
                return Err("external image in native GLB".into());
            }
            img["bufferView"] = json!(out.copy_view(doc, &img["bufferView"])?);
        }
    }
    Ok(())
}

fn container(root: &Value, mut bin: Vec<u8>) -> Res<Vec<u8>> {
    let mut header = encode(root)?;
    header.resize(header.len().next_multiple_of(4), b' ');
    let n = bin.len();
    reserve(&mut bin, header.len() + 28)?;
    let end = header.len() + 20;
    let total = end + 8 + n;
    bin.resize(total, 0);
    bin.copy_within(0..n, end + 8);
    bin[..4].copy_from_slice(b"glTF");
    bin[4..8].copy_from_slice(&2u32.to_le_bytes());
    bin[8..12].copy_from_slice(&(total as u32).to_le_bytes());
    bin[12..16].copy_from_slice(&(header.len() as u32).to_le_bytes());
    bin[16..20].copy_from_slice(b"JSON");
    bin[20..end].copy_from_slice(&header);
    bin[end..end + 4].copy_from_slice(&(n as u32).to_le_bytes());
    bin[end + 4..end + 8].copy_from_slice(b"BIN\0");
    Ok(bin)
}

pub(super) fn build(doc: &Doc<'_>, parts: &[Part], plan: &Plan, opts: &Options) -> Res<Built> {
    let mut root = json!({});
    for (key, value) in doc.root.as_object().ok_or("invalid GLB root")? {
        if !matches!(
            key.as_str(),
            "accessors" | "bufferViews" | "buffers" | "meshes" | "nodes"
        ) {
            root[key] = value.clone();
        }
    }
    let source_nodes = list(&doc.root, "nodes")?;
    let mut leader: Vec<usize> = (0..source_nodes.len()).collect();
    for g in &plan.groups {
        for &i in &g.members {
            leader[parts[i].node] = parts[g.members[0]].node;
        }
    }
    let mut remap = vec![0; source_nodes.len()];
    let mut nodes = Vec::new();
    for (i, n) in source_nodes.iter().enumerate() {
        if leader[i] == i {
            remap[i] = nodes.len();
            nodes.push(n.clone());
        } else {
            remap[i] = remap[leader[i]];
        }
    }
    let mut ordered = vec![false; doc.geometries];
    let mut occurrences = vec![0; doc.geometries];
    // The topology exporter attaches source polygon IDs to original face
    // order. Preserve that order for all users of a metadata-bearing buffer.
    for part in parts {
        if source_nodes[part.node].get("extras").is_some() {
            for p in &doc.meshes[part.mesh] {
                ordered[p.geometry] = true;
            }
        }
    }
    for (mi, m) in doc.meshes.iter().enumerate() {
        let mesh = &doc.root["meshes"][mi];
        for (k, p) in m.iter().enumerate() {
            ordered[p.geometry] |= !p.opaque
                || mesh.get("extras").is_some()
                || mesh["primitives"][k].get("extras").is_some();
            occurrences[p.geometry] += 1;
        }
    }
    let shared: Vec<_> = occurrences.into_iter().map(|n| n > 1).collect();
    let mut out = Writer {
        counts: vec![Counts::default(); doc.geometries],
        ..Writer::default()
    };
    let mut meshes = Vec::<Value>::new();
    let mut mesh_ids = HashMap::new();
    let mut ranges = json!({});
    let mut names: HashSet<_> = source_nodes
        .iter()
        .filter_map(|n| n["name"].as_str())
        .map(str::to_owned)
        .collect();
    let mut suffix = 0;
    for g in &plan.groups {
        operation::checkpoint()?;
        let part = &parts[g.members[0]];
        let node = remap[part.node];
        let n = &mut nodes[node];
        let source_mesh = &doc.root["meshes"][part.mesh];
        let mut label = None;
        if g.kind != Kind::Single {
            let stem = match g.kind {
                Kind::Instances => "Instances",
                _ if opts.mode == Mode::Joint => part.joint_name(doc).unwrap_or("Joint"),
                _ => "Batch",
            };
            let base = format!("{stem}.M{}", doc.meshes[part.mesh][0].material);
            let mut name = base.clone();
            while !names.insert(name.clone()) {
                name = format!("{base}.{suffix}");
                suffix += 1;
            }
            if g.kind == Kind::Instances {
                *n = json!({"extensions":{"EXT_mesh_gpu_instancing":out.instances(parts, g, opts)?}});
                extension(&mut root, "EXT_mesh_gpu_instancing")?;
            }
            n["name"] = json!(name);
            label = Some(name);
        }
        let mesh = if g.kind != Kind::Batch
            && let Some(&id) = mesh_ids.get(&part.mesh)
        {
            id
        } else {
            let id = meshes.len();
            let mut m = source_mesh.clone();
            if g.kind == Kind::Batch {
                m["name"] = json!(label);
            } else {
                mesh_ids.insert(part.mesh, id);
            }
            for (k, template) in list(source_mesh, "primitives")?.iter().enumerate() {
                let inputs: Vec<_> = g
                    .members
                    .iter()
                    .take(if g.kind == Kind::Batch {
                        g.members.len()
                    } else {
                        1
                    })
                    .map(|&i| &doc.meshes[parts[i].mesh][k])
                    .collect();
                m["primitives"][k] =
                    out.primitive(doc, &inputs, template.clone(), opts, &ordered, &shared)?;
            }
            meshes.push(m);
            id
        };
        n["mesh"] = json!(mesh);
        let name = meshes[mesh]["name"].as_str().unwrap_or(&part.name);
        out.ranges(doc, parts, g, &mut ranges, Destination { node, mesh, name });
    }
    let mesh_count = meshes.len();
    root["nodes"] = Value::Array(nodes);
    root["meshes"] = Value::Array(meshes);
    remap_nodes(&mut root, &remap, &mut out, doc)?;
    root["accessors"] = Value::Array(out.acc);
    root["bufferViews"] = Value::Array(out.views);
    let binary_bytes = out.bin.len();
    root["buffers"] = json!([{"byteLength":binary_bytes}]);
    if out.quantized {
        extension(&mut root, "KHR_mesh_quantization")?;
    }
    if out.compressed_views > 0 {
        extension(&mut root, "EXT_meshopt_compression")?;
        root["buffers"].as_array_mut().unwrap().push(json!({
            "byteLength":out.decoded, "extensions":{"EXT_meshopt_compression":{"fallback":true}}
        }));
    }
    let required = Value::Array(optional_list(&root, "extensionsRequired")?.to_vec());
    let bytes = container(&root, out.bin)?;
    Ok(Built {
        bytes,
        ranges,
        counts: out.counts,
        meshes: mesh_count,
        binary_bytes,
        decoded_bytes: binary_bytes - out.compressed_span + out.decoded,
        compressed_views: out.compressed_views,
        quant_error: out.quant_error,
        required,
    })
}
